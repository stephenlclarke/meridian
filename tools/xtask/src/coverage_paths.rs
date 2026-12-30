//! Resolve Cobertura source paths before Sonar imports the report.
//! Collect all source roots first, even when they follow the classes.
use crate::Result;
use std::{
    collections::BTreeSet,
    fs,
    io::Write,
    path::{Component, Path, PathBuf},
};
use tempfile::NamedTempFile;
use xml::{EmitterConfig, ParserConfig, reader::XmlEvent as Event, writer::XmlEvent as Output};

fn parse(data: &[u8]) -> impl Iterator<Item = xml::reader::Result<Event>> + '_ {
    ParserConfig::new()
        .cdata_to_characters(true)
        .whitespace_to_characters(true)
        .ignore_comments(true)
        .create_reader(data)
        .into_iter()
}

fn roots(root: &Path, data: &[u8]) -> Result<Vec<PathBuf>> {
    let mut roots = vec![root.to_owned()];
    let mut stack = Vec::new();
    let mut text = String::new();
    for item in parse(data) {
        match item? {
            Event::StartElement { name, .. } => {
                stack.push(name.local_name);
                text.clear();
            }
            Event::Characters(value) => text.push_str(&value),
            Event::EndElement { .. } => {
                if stack.len() == 3 && stack[1] == "sources" && stack[2] == "source" {
                    let dir = root.join(&text).canonicalize()?;
                    if !dir.is_dir() || !dir.starts_with(root) {
                        return Err("Coverage source directory is outside the project".into());
                    }
                    roots.push(dir);
                }
                stack.pop();
            }
            _ => (),
        }
    }
    Ok(roots)
}

fn resolve(root: &Path, bases: &[PathBuf], name: &str) -> Result<String> {
    if name.is_empty()
        || Path::new(name)
            .components()
            .any(|c| c == Component::ParentDir)
    {
        return Err("Invalid coverage filename".into());
    }
    let files = bases
        .iter()
        .filter_map(|base| base.join(name).canonicalize().ok())
        .filter(|file| file.is_file() && file.starts_with(root))
        .collect::<BTreeSet<_>>();
    if files.len() != 1 {
        return Err(format!("Coverage filename is absent or ambiguous: {name}").into());
    }
    Ok(files
        .first()
        .ok_or("unresolved source")?
        .strip_prefix(root)?
        .to_str()
        .ok_or("non-UTF8 source")?
        .replace(std::path::MAIN_SEPARATOR, "/"))
}

fn source_block(writer: &mut xml::EventWriter<&mut Vec<u8>>, root: &Path) -> Result<()> {
    writer.write(Output::start_element("sources"))?;
    writer.write(Output::start_element("source"))?;
    writer.write(Output::characters(root.to_str().ok_or("non-UTF8 root")?))?;
    writer.write(Output::end_element())?;
    writer.write(Output::end_element())?;
    Ok(())
}

fn normalize(root: &Path, input: &Path, dest: &Path) -> Result<Vec<String>> {
    let root = root.canonicalize()?;
    if dest.is_symlink() || dest.canonicalize().ok().as_ref() == Some(&input.canonicalize()?) {
        return Err("Keep the original coverage report unchanged".into());
    }
    let data = fs::read(input)?;
    let bases = roots(&root, &data)?;
    let mut names = Vec::new();
    let mut result = b"<?xml version='1.0' encoding='utf-8'?>\n".to_vec();
    let mut writer = EmitterConfig::new()
        .write_document_declaration(false)
        .create_writer(&mut result);
    let mut depth = 0;
    let mut in_sources = false;
    let mut replaced = false;
    let mut after_sources = false;
    for item in parse(&data) {
        let mut event = item?;
        match &mut event {
            Event::StartDocument { .. }
            | Event::EndDocument
            | Event::ProcessingInstruction { .. } => continue,
            Event::StartElement {
                name, attributes, ..
            } => {
                after_sources = false;
                depth += 1;
                if depth == 2 && name.local_name == "sources" {
                    if replaced {
                        return Err("Duplicate coverage sources".into());
                    }
                    source_block(&mut writer, &root)?;
                    replaced = true;
                    in_sources = true;
                }
                if name.local_name == "class" && !in_sources {
                    let attr = attributes
                        .iter_mut()
                        .find(|a| a.name.local_name == "filename")
                        .ok_or("Missing coverage filename")?;
                    attr.value = resolve(&root, &bases, &attr.value)?;
                    names.push(attr.value.clone());
                }
            }
            Event::EndElement { .. } => {
                depth -= 1;
                if depth == 1 && in_sources {
                    in_sources = false;
                    after_sources = true;
                    continue;
                }
                if depth == 0 && !replaced {
                    source_block(&mut writer, &root)?;
                }
            }
            Event::Characters(_) if after_sources => continue,
            _ => (),
        }
        if !in_sources && let Some(output) = event.as_writer_event() {
            writer.write(output)?;
        }
    }
    if names.is_empty() {
        return Err("Coverage report has no source classes".into());
    }
    let parent = dest
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let mut tmp = NamedTempFile::new_in(parent)?;
    tmp.write_all(&result)?;
    tmp.persist(dest)?;
    Ok(names)
}

pub fn run(args: &[String]) -> Result<()> {
    let [root, input, output] = args else {
        return Err("coverage-paths ROOT INPUT OUTPUT".into());
    };
    let files = normalize(Path::new(root), Path::new(input), Path::new(output))?;
    println!(
        "Bound {} coverage source files with unchanged line and branch measurements",
        files.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests;
