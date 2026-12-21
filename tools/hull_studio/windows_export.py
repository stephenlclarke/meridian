"""Publish a Studio package using names relative to an open Windows directory."""

from contextlib import contextmanager, ExitStack
import ctypes as c
from ctypes import wintypes as w
import os
from pathlib import PureWindowsPath
import stat


READ_ATTRIBUTES = 0x80
TRAVERSE = 0x20
ADD_FILE = 0x02
SYNCHRONIZE = 0x00100000
DELETE = 0x00010000
GENERIC_WRITE = 0x40000000
SHARE_READ_WRITE = 0x03
OPEN_EXISTING = 1  # NtCreateFile disposition
CREATE_NEW = 2
OPEN_REPARSE_POINT = 0x00200000
SYNCHRONOUS_NONALERT = 0x20
VOLUME_NAME_NONE = 0x04


class UnicodeString(c.Structure):
    _fields_ = [("length", c.c_ushort), ("capacity", c.c_ushort), ("buffer", w.LPWSTR)]


class ObjectAttributes(c.Structure):
    _fields_ = [
        ("length", w.ULONG), ("root", w.HANDLE), ("name", c.POINTER(UnicodeString)),
        ("flags", w.ULONG), ("descriptor", c.c_void_p), ("quality", c.c_void_p),
    ]


class IoStatus(c.Structure):
    _fields_ = [("status_or_pointer", c.c_void_p), ("information", c.c_size_t)]


class AttributeTag(c.Structure):
    _fields_ = [("attributes", w.DWORD), ("tag", w.DWORD)]


class RenameInformation(c.Structure):
    _fields_ = [
        ("replace", w.ULONG), ("root", w.HANDLE), ("name_length", w.ULONG),
        ("name", c.c_ushort * 1),
    ]


class AlternateName(c.Structure):
    _fields_ = [("length", w.ULONG), ("name", c.c_ushort * 13)]


def bind(library, name, result, *arguments):
    function = getattr(library, name)
    function.argtypes = arguments
    function.restype = result
    return function


kernel = c.WinDLL("kernel32", use_last_error=True)
ntdll = c.WinDLL("ntdll", use_last_error=True)
open_root = bind(kernel, "CreateFileW", w.HANDLE,
                 w.LPCWSTR, w.DWORD, w.DWORD, c.c_void_p, w.DWORD, w.DWORD, w.HANDLE)
close = bind(kernel, "CloseHandle", w.BOOL, w.HANDLE)
get_info = bind(kernel, "GetFileInformationByHandleEx", w.BOOL, w.HANDLE, c.c_int, c.c_void_p, w.DWORD)
get_final_path = bind(kernel, "GetFinalPathNameByHandleW", w.DWORD, w.HANDLE, w.LPWSTR, w.DWORD, w.DWORD)
compare_name = bind(kernel, "CompareStringOrdinal", c.c_int, w.LPCWSTR, c.c_int, w.LPCWSTR, c.c_int, w.BOOL)
write_file = bind(kernel, "WriteFile", w.BOOL,
                  w.HANDLE, c.c_void_p, w.DWORD, c.POINTER(w.DWORD), c.c_void_p)
flush = bind(kernel, "FlushFileBuffers", w.BOOL, w.HANDLE)
nt_create = bind(ntdll, "NtCreateFile", w.LONG,
                 c.POINTER(w.HANDLE), w.ULONG, c.POINTER(ObjectAttributes), c.POINTER(IoStatus),
                 c.c_void_p, w.ULONG, w.ULONG, w.ULONG, w.ULONG, c.c_void_p, w.ULONG)
nt_set_info = bind(ntdll, "NtSetInformationFile", w.LONG,
                   w.HANDLE, c.POINTER(IoStatus), c.c_void_p, w.ULONG, c.c_int)
nt_query_info = bind(ntdll, "NtQueryInformationFile", w.LONG,
                     w.HANDLE, c.POINTER(IoStatus), c.c_void_p, w.ULONG, c.c_int)
win_error_code = bind(ntdll, "RtlNtStatusToDosError", w.ULONG, w.LONG)


def reserved_filename(name):
    is_reserved = getattr(os.path, "isreserved", None)
    if is_reserved is not None:
        return is_reserved(name)
    return (PureWindowsPath(name).is_reserved() or name.endswith((".", " "))
            or any(ord(character) < 32 or character in '\\/:*?"<>|' for character in name))


def check_path_components(path):
    if any(reserved_filename(part) for part in path.parts[1:]):
        raise ValueError("Studio export requires an ordinary Windows filename and directory path")
    # Short DOS names can resolve to different spellings without redirecting.
    for component in (*reversed(path.parents), path):
        try:
            attributes = component.lstat().st_file_attributes
        except FileNotFoundError:
            return
        if attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT:
            raise ValueError("Studio export refuses symbolic links and directory redirects")


def open_child(parent, name, access, sharing, disposition=OPEN_EXISTING):
    data = name.encode("utf-16-le", errors="surrogatepass")
    name_buffer = c.create_string_buffer(data + b"\0\0")
    name_info = UnicodeString(len(data), len(data) + 2, c.cast(name_buffer, w.LPWSTR))
    attributes = ObjectAttributes(c.sizeof(ObjectAttributes), parent, c.pointer(name_info), 0x40, None, None)
    handle = w.HANDLE()
    result = nt_create(
        c.byref(handle), access | SYNCHRONIZE, c.byref(attributes), c.byref(IoStatus()),
        None, 0x80, sharing, disposition, OPEN_REPARSE_POINT | SYNCHRONOUS_NONALERT, None, 0,
    )
    if result < 0:
        raise c.WinError(win_error_code(result))
    return handle.value


def is_directory(handle):
    info = AttributeTag()
    if not get_info(handle, 9, c.byref(info), c.sizeof(info)):  # FileAttributeTagInfo
        raise c.WinError(c.get_last_error())
    if info.attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT:
        raise ValueError("Studio export refuses symbolic links and directory redirects")
    return bool(info.attributes & stat.FILE_ATTRIBUTE_DIRECTORY)


@contextmanager
def open_directory(path):
    parts = path.parts[1:]
    access = TRAVERSE | READ_ATTRIBUTES
    with ExitStack() as handles:
        handle = open_root(
            path.anchor, access | (0 if parts else ADD_FILE), SHARE_READ_WRITE,
            None, 3, 0x02000000 | OPEN_REPARSE_POINT, None,
        )
        if handle == c.c_void_p(-1).value:
            raise c.WinError(c.get_last_error())
        handles.callback(close, handle)
        if not is_directory(handle):
            raise ValueError("Studio export requires an output directory")
        for index, part in enumerate(parts, start=1):
            child_access = access | (ADD_FILE if index == len(parts) else 0)
            handle = open_child(handle, part, child_access, SHARE_READ_WRITE)
            handles.callback(close, handle)
            if not is_directory(handle):
                raise ValueError("Studio export requires an output directory")
        yield handle


def rename_file(file, parent, name):
    encoded = name.encode("utf-16-le", errors="surrogatepass")
    offset = RenameInformation.name.offset
    data = c.create_string_buffer(max(c.sizeof(RenameInformation), offset + len(encoded) + 2))
    information = RenameInformation.from_buffer(data)
    information.replace, information.root, information.name_length = 1, parent, len(encoded)
    c.memmove(c.addressof(data) + offset, encoded, len(encoded))
    result = nt_set_info(file, c.byref(IoStatus()), data, len(data), 10)  # FileRenameInformation
    if result < 0:
        raise c.WinError(win_error_code(result))


def has_alternate_name(file):
    info = AlternateName()
    result = nt_query_info(file, c.byref(IoStatus()), c.byref(info), c.sizeof(info), 21)  # FileAlternateNameInformation
    if result >= 0:
        return info.length > 0
    unavailable = {
        0xC0000002,  # STATUS_NOT_IMPLEMENTED
        0xC0000003,  # STATUS_INVALID_INFO_CLASS
        0xC0000010,  # STATUS_INVALID_DEVICE_REQUEST
        0xC0000034,  # STATUS_OBJECT_NAME_NOT_FOUND
        0xC00000BB,  # STATUS_NOT_SUPPORTED
    }
    if (result & 0xFFFFFFFF) not in unavailable:
        raise c.WinError(win_error_code(result))
    return False


def verified_existing_name(file, requested):
    size = get_final_path(file, None, 0, VOLUME_NAME_NONE)
    if not size:
        raise c.WinError(c.get_last_error())
    buffer = c.create_unicode_buffer(size)
    length = get_final_path(file, buffer, size, VOLUME_NAME_NONE)
    if not length:
        raise c.WinError(c.get_last_error())
    if length >= size:
        raise OSError("Studio export name changed during validation")
    existing = PureWindowsPath(buffer.value).name
    relation = compare_name(existing, -1, requested, -1, True)
    if not relation:
        raise c.WinError(c.get_last_error())
    # Lookup has already applied the volume's name rules. Only a file with a
    # separate short name needs an unambiguous full-name comparison.
    if relation != 2 and has_alternate_name(file):  # CSTR_EQUAL
        raise ValueError("Use the existing export file's full name to replace it")
    return existing


def publish(parent, temporary, target, payload):
    try:
        existing = open_child(parent, target, READ_ATTRIBUTES, SHARE_READ_WRITE)
    except FileNotFoundError:
        pass
    else:
        try:
            if is_directory(existing):
                raise ValueError("Studio export refuses to replace a directory")
            target = verified_existing_name(existing, target)
        finally:
            close(existing)

    file = open_child(parent, temporary, GENERIC_WRITE | DELETE, 0, CREATE_NEW)
    try:
        written = w.DWORD()
        if not write_file(file, payload, len(payload), c.byref(written), None) or not flush(file):
            raise c.WinError(c.get_last_error())
        if written.value != len(payload):
            raise OSError("Incomplete Studio export write")
        rename_file(file, parent, target)
    except BaseException:
        delete = c.c_ubyte(1)
        nt_set_info(file, c.byref(IoStatus()), c.byref(delete), c.sizeof(delete), 13)  # FileDispositionInformation
        raise
    finally:
        close(file)
