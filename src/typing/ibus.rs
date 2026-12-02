use std::collections::HashMap;
use std::time::Duration;

use anyhow::{Context, Result, ensure};
use zbus::proxy::CacheProperties;
use zbus::zvariant::{OwnedObjectPath, OwnedValue, StructureBuilder, Value};
use zbus::{ObjectServer, Proxy, fdo, interface, object_server::SignalEmitter};

const SERVICE: &str = "org.freedesktop.IBus";
const BUS_PATH: &str = "/org/freedesktop/IBus";
const ENGINE: &str = "soletrando-dictation";
const ENGINE_PATH: &str = "/org/freedesktop/IBus/Engine/Soletrando";
const COMPONENT_REMOVAL_TIMEOUT: Duration = Duration::from_millis(600);

struct Factory;

#[interface(name = "org.freedesktop.IBus.Factory")]
impl Factory {
    async fn create_engine(
        &self,
        name: &str,
        #[zbus(object_server)] server: &ObjectServer,
    ) -> fdo::Result<OwnedObjectPath> {
        if name != ENGINE {
            return Err(fdo::Error::InvalidArgs("Unknown input engine".into()));
        }
        server
            .at(ENGINE_PATH, Engine)
            .await
            .map_err(|error| fdo::Error::Failed(error.to_string()))?;
        OwnedObjectPath::try_from(ENGINE_PATH)
            .map_err(|error| fdo::Error::Failed(error.to_string()))
    }
}

struct Engine;

#[interface(name = "org.freedesktop.IBus.Engine")]
impl Engine {
    #[zbus(property)]
    fn focus_id(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn active_surrounding_text(&self) -> bool {
        false
    }

    #[zbus(property)]
    fn set_content_type(&mut self, _content_type: (u32, u32)) {}

    fn focus_in(&self) {}
    fn focus_out(&self) {}

    fn enable(&self) {}
    fn disable(&self) {}
    fn reset(&self) {}
    fn set_capabilities(&self, _capabilities: u32) {}
    fn set_cursor_location(&self, _x: i32, _y: i32, _width: i32, _height: i32) {}

    fn process_key_event(&self, _symbol: u32, _code: u32, _state: u32) -> bool {
        false
    }

    #[zbus(signal)]
    async fn commit_text(signal: &SignalEmitter<'_>, text: Value<'_>) -> zbus::Result<()>;
}

pub(super) async fn insert(text: &str) -> Result<()> {
    let address = tokio::process::Command::new("ibus")
        .arg("address")
        .kill_on_drop(true)
        .output()
        .await
        .context("The desktop input method IBus is unavailable")?;
    let address = std::str::from_utf8(&address.stdout)?.trim();
    ensure!(
        !address.is_empty(),
        "The desktop input method IBus is unavailable"
    );

    let control = zbus::connection::Builder::address(address)?
        .build()
        .await
        .context("Cannot connect to the desktop input method")?;
    let control = input_bus(&control).await?;
    let target = focused_context(&control).await?;
    let previous = current_engine(&control).await?;
    let engine = zbus::connection::Builder::address(address)?
        .serve_at("/org/freedesktop/IBus/Factory", Factory)?
        .build()
        .await?;
    let bus = input_bus(&engine).await?;
    bus.call::<_, _, ()>("RegisterComponent", &(component()?,))
        .await?;

    let result = async {
        bus.call::<_, _, ()>("SetGlobalEngine", &(ENGINE,)).await?;
        // IBus does not always send a fresh focus callback when an engine
        // changes inside the same focused input context.
        ensure!(
            focused_context(&bus).await? == target && current_engine(&bus).await? == ENGINE,
            "The focused text field changed before dictation was inserted"
        );
        let attributes = Value::from(
            serializable("IBusAttrList")
                .add_field(Vec::<Value<'_>>::new())
                .build()?,
        );
        let text = serializable("IBusText")
            .add_field(text)
            .add_field(attributes)
            .build()?;
        let signal = SignalEmitter::new(&engine, ENGINE_PATH)?;
        Engine::commit_text(&signal, Value::from(text)).await?;
        Ok(())
    }
    .await;
    if current_engine(&bus).await.as_deref().ok() == Some(ENGINE) {
        let _ = bus.call::<_, _, ()>("SetGlobalEngine", &(&previous,)).await;
    }
    drop(bus);
    // IBus can clear a built-in keyboard engine when a component unregisters.
    // Use a separate connection to check the selection once removal is complete.
    if let Err(error) = close_and_restore(engine, &control, &previous).await {
        eprintln!("Cannot restore the desktop keyboard engine. {error:#}");
    }
    result
}

async fn focused_context(bus: &Proxy<'_>) -> Result<OwnedObjectPath> {
    let path: OwnedObjectPath = bus.get_property("CurrentInputContext").await?;
    // The IBus daemon creates InputContext_1 at startup as its placeholder
    // for global engine selection when no client has focus.
    let has_client = path
        .as_str()
        .strip_prefix("/org/freedesktop/IBus/InputContext_")
        .and_then(|id| id.parse::<u32>().ok())
        .is_some_and(|id| id > 1);
    ensure!(has_client, "IBus has no focused client text field");
    Ok(path)
}

async fn input_bus(connection: &zbus::Connection) -> zbus::Result<Proxy<'_>> {
    zbus::proxy::Builder::<Proxy<'_>>::new(connection)
        .destination(SERVICE)?
        .path(BUS_PATH)?
        .interface(SERVICE)?
        .cache_properties(CacheProperties::No)
        .build()
        .await
}

async fn close_and_restore(
    engine: zbus::Connection,
    control: &Proxy<'_>,
    previous: &str,
) -> Result<()> {
    engine.close().await?;
    tokio::time::timeout(COMPONENT_REMOVAL_TIMEOUT, async {
        loop {
            let active: Vec<OwnedValue> = control.get_property("ActiveEngines").await?;
            if !active
                .iter()
                .any(|engine| engine_name(engine).ok() == Some(ENGINE))
            {
                break Ok::<_, anyhow::Error>(());
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await??;
    if current_engine(control).await.is_err() {
        control
            .call::<_, _, ()>("SetGlobalEngine", &(previous,))
            .await?;
    }
    Ok(())
}

async fn current_engine(bus: &Proxy<'_>) -> Result<String> {
    let current: OwnedValue = bus.get_property("GlobalEngine").await?;
    engine_name(&current).map(str::to_owned)
}

fn engine_name<'a>(value: &'a Value<'_>) -> Result<&'a str> {
    let description = match value {
        Value::Value(inner) => return engine_name(inner),
        Value::Structure(description) => description,
        _ => anyhow::bail!("IBus returned an invalid keyboard engine"),
    };
    description
        .fields()
        .get(2)
        .and_then(|value| <&str>::try_from(value).ok())
        .context("IBus did not report the current keyboard engine")
}

fn serializable(name: &str) -> StructureBuilder<'_> {
    StructureBuilder::new()
        .add_field(name)
        .add_field(HashMap::<&str, Value<'_>>::new())
}

fn component() -> Result<Value<'static>> {
    let engine = serializable("IBusEngineDesc")
        .add_field(ENGINE)
        .add_field("Soletrando Dictation")
        .add_field("Insert the current transcription")
        .add_field("") // Language-independent input.
        .add_field("") // License.
        .add_field("") // Author.
        .add_field("audio-input-microphone")
        .add_field("default") // Preserve the current keyboard layout.
        .add_field(0u32) // Rank.
        .add_field("") // Engine hotkeys.
        .add_field("") // Symbol.
        .add_field("") // Setup command.
        .add_field("") // Layout variant.
        .add_field("") // Layout options.
        .add_field(env!("CARGO_PKG_VERSION"))
        .add_field("") // Text domain.
        .add_field("") // Icon property.
        .build()?;
    let component = serializable("IBusComponent")
        .add_field("dev.soletrando.InputEngine")
        .add_field("Soletrando dictation input")
        .add_field(env!("CARGO_PKG_VERSION"))
        .add_field("") // License.
        .add_field("") // Author.
        .add_field("") // Homepage.
        .add_field("") // Executable. This component is registered by the running app.
        .add_field("") // Text domain.
        .add_field(Vec::<Value<'_>>::new()) // Observed paths.
        .add_field(vec![Value::from(engine)])
        .build()?;
    Ok(Value::from(component))
}

#[cfg(test)]
#[tokio::test]
#[ignore = "requires an isolated IBus desktop with a focused text field"]
async fn insert_portuguese_into_focused_editor() -> Result<()> {
    insert("Olá, ").await?;
    insert("coração!").await
}
