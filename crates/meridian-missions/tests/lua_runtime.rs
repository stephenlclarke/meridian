use mlua::state::{GcGenParams, GcIncParams, GcMode};
use mlua::{Lua, MetaMethod, UserData, UserDataFields};

#[test]
fn lua55_gc_reports_the_previous_mode_with_and_without_parameters() -> mlua::Result<()> {
    let lua = Lua::new();
    lua.gc_set_mode(GcMode::Incremental(
        GcIncParams::default()
            .pause(200)
            .step_multiplier(100)
            .step_size(400),
    ));
    let previous = lua.gc_set_mode(GcMode::Generational(
        GcGenParams::default()
            .minor_multiplier(25)
            .minor_to_major(125)
            .major_to_minor(75),
    ));
    assert!(matches!(previous, GcMode::Incremental(_)));
    let parameters = || {
        lua.load(
            "return collectgarbage('param', 'pause'), collectgarbage('param', 'stepmul'), \
             collectgarbage('param', 'stepsize'), collectgarbage('param', 'minormul'), \
             collectgarbage('param', 'minormajor'), collectgarbage('param', 'majorminor')",
        )
        .eval::<(i32, i32, i32, i32, i32, i32)>()
    };
    assert_eq!(parameters()?, (200, 100, 400, 25, 125, 75));
    let previous = lua.gc_set_mode(GcMode::Incremental(GcIncParams::default()));
    assert!(matches!(previous, GcMode::Generational(_)));
    let previous = lua.gc_set_mode(GcMode::Generational(GcGenParams::default()));
    assert!(matches!(previous, GcMode::Incremental(_)));
    assert_eq!(parameters()?, (200, 100, 400, 25, 125, 75));
    Ok(())
}

struct StaticField;
impl UserData for StaticField {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_field("kind", "static");
    }
}

struct TableIndex;
impl UserData for TableIndex {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_meta_field_with(MetaMethod::Index, |lua| {
            let index = lua.create_table()?;
            index.set("fallback", 17)?;
            Ok(index)
        });
        fields.add_field("kind", "table");
    }
}

struct FunctionIndex;
impl UserData for FunctionIndex {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_meta_field_with(MetaMethod::Index, |lua| {
            lua.create_function(|_, (_, key): (mlua::AnyUserData, String)| Ok(key))
        });
        fields.add_field("kind", "function");
    }
}

#[test]
fn userdata_fields_coexist_with_default_table_and_function_indexes() -> mlua::Result<()> {
    let lua = Lua::new();
    let globals = lua.globals();
    globals.set("plain", StaticField)?;
    globals.set("table_index", TableIndex)?;
    globals.set("function_index", FunctionIndex)?;
    assert_eq!(lua.load("return plain.kind").eval::<String>()?, "static");
    assert_eq!(
        lua.load("return table_index.kind").eval::<String>()?,
        "table"
    );
    assert_eq!(lua.load("return table_index.fallback").eval::<i32>()?, 17);
    assert_eq!(
        lua.load("return function_index.kind").eval::<String>()?,
        "function"
    );
    assert_eq!(
        lua.load("return function_index.fallback")
            .eval::<String>()?,
        "fallback"
    );
    Ok(())
}
