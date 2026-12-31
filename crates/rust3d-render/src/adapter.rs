use std::{
    convert::Infallible,
    fmt,
    str::FromStr,
    sync::{Mutex, PoisonError},
};

use crate::RenderError;

/// Environment variable consulted by [`AdapterPreference::Auto`].
const ENV: &str = "RUST3D_ADAPTER";

/// Which graphics driver to render with.
///
/// Drivers that have not passed Vulkan conformance (such as VROOOM, for now)
/// are used only if no conformant driver matches, and a warning is logged.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[non_exhaustive]
pub enum AdapterPreference {
    /// Whatever the `RUST3D_ADAPTER` environment variable says (`software` or
    /// part of a name), or else the fastest adapter, which is a software one if
    /// there is nothing better.
    #[default]
    Auto,
    /// An adapter that runs on the CPU, even if there is a GPU. Useful for
    /// pictures that should not depend on the machine's hardware.
    Software,
    /// The first adapter whose name or driver contains this, ignoring case.
    Named(String),
}

impl FromStr for AdapterPreference {
    type Err = Infallible;

    /// `auto`, `software`, or else part of an adapter's name.
    fn from_str(s: &str) -> Result<Self, Infallible> {
        Ok(match s {
            "" | "auto" => Self::Auto,
            "software" => Self::Software,
            name => Self::Named(name.to_owned()),
        })
    }
}

/// Describes a graphics driver.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterInfo {
    /// Device name.
    pub name: String,
    /// Graphics API, e.g. `vulkan`.
    pub backend: String,
    /// Driver name and version.
    pub driver: String,
    /// Whether it runs on the CPU.
    pub software: bool,
    /// Whether the driver claims conformance to its graphics API.
    pub conformant: bool,
}

impl AdapterInfo {
    fn new(info: &wgpu::AdapterInfo, conformant: bool) -> Self {
        Self {
            name: info.name.clone(),
            backend: info.backend.to_string(),
            driver: format!("{} {}", info.driver, info.driver_info).trim().to_owned(),
            software: info.device_type == wgpu::DeviceType::Cpu,
            conformant,
        }
    }
}

impl fmt::Display for AdapterInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.name, self.backend)
    }
}

/// Every adapter on this machine. Not available in browsers, which offer one.
#[cfg(not(target_family = "wasm"))]
pub fn list_adapters() -> Vec<AdapterInfo> {
    pollster::block_on(all_adapters())
}

async fn all_adapters() -> Vec<AdapterInfo> {
    let list = async |conformant_only| {
        let adapters = instance(conformant_only).enumerate_adapters(wgpu::Backends::all()).await;
        adapters.iter().map(wgpu::Adapter::get_info).collect::<Vec<_>>()
    };
    let conformant = list(true).await;
    let all = list(false).await;
    all.iter().map(|info| AdapterInfo::new(info, conformant.contains(info))).collect()
}

/// An adapter, plus the surface it was chosen for, if any.
pub(crate) struct Selection {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub info: AdapterInfo,
    pub surface: Option<wgpu::Surface<'static>>,
}

/// Finds an adapter. `create_surface` may be called more than once, because a
/// surface is tied to the instance that made it.
pub(crate) async fn select(
    preference: &AdapterPreference,
    create_surface: &dyn Fn(&wgpu::Instance) -> Result<Option<wgpu::Surface<'static>>, RenderError>,
) -> Result<Selection, RenderError> {
    let from_env;
    let preference = match (preference, std::env::var(ENV)) {
        (AdapterPreference::Auto, Ok(value)) => {
            from_env = value.parse().unwrap_or_default();
            &from_env
        }
        _ => preference,
    };
    if cfg!(target_family = "wasm") {
        return select_in_browser(create_surface).await;
    }
    for conformant_only in [true, false] {
        let instance = instance(conformant_only);
        let surface = create_surface(&instance)?;
        if let Some(adapter) = find(&instance, surface.as_ref(), preference).await {
            let info = AdapterInfo::new(&adapter.get_info(), conformant_only);
            if !conformant_only {
                log::warn!("{info} is not a conformant driver; rendering may be incorrect");
            }
            log::info!("rendering with {info}");
            return Ok(Selection { instance, adapter, info, surface });
        }
    }
    Err(RenderError::NoAdapter {
        wanted: preference.clone(),
        available: all_adapters().await.iter().map(ToString::to_string).collect(),
    })
}

/// Browsers offer one adapter. Many, mostly on phones, have only WebGL, or have
/// WebGPU without being able to use it, which takes time to find out.
async fn select_in_browser(
    create_surface: &dyn Fn(&wgpu::Instance) -> Result<Option<wgpu::Surface<'static>>, RenderError>,
) -> Result<Selection, RenderError> {
    // Conformance is the browser's business.
    let instance = wgpu::util::new_instance_with_webgpu_detection(descriptor(false)).await;
    let surface = create_surface(&instance)?;
    let options = wgpu::RequestAdapterOptions {
        // Browsers know best which GPU they can show pictures from. Asking for the
        // fast one crashes Firefox on some laptops with two.
        power_preference: wgpu::PowerPreference::None,
        compatible_surface: surface.as_ref(),
        ..Default::default()
    };
    let adapter = instance
        .request_adapter(&options)
        .await
        .map_err(|error| RenderError::Browser(error.to_string()))?;
    let info = AdapterInfo::new(&adapter.get_info(), true);
    Ok(Selection { instance, adapter, info, surface })
}

/// wgpu hides non-conformant Vulkan drivers unless it is told not to.
fn instance(conformant_only: bool) -> wgpu::Instance {
    // Drivers are loaded here, which with NVIDIA's crashes if two threads do it.
    static LOADING: Mutex<()> = Mutex::new(());
    let _guard = LOADING.lock().unwrap_or_else(PoisonError::into_inner);
    wgpu::Instance::new(descriptor(conformant_only))
}

fn descriptor(conformant_only: bool) -> wgpu::InstanceDescriptor {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle_from_env();
    descriptor
        .flags
        .set(wgpu::InstanceFlags::ALLOW_UNDERLYING_NONCOMPLIANT_ADAPTER, !conformant_only);
    descriptor
}

async fn find(
    instance: &wgpu::Instance,
    surface: Option<&wgpu::Surface<'static>>,
    preference: &AdapterPreference,
) -> Option<wgpu::Adapter> {
    let matches: Box<dyn Fn(&wgpu::AdapterInfo) -> bool> = match preference {
        AdapterPreference::Auto => {
            let options = wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: surface,
                ..Default::default()
            };
            return instance.request_adapter(&options).await.ok();
        }
        AdapterPreference::Software => Box::new(|info| info.device_type == wgpu::DeviceType::Cpu),
        AdapterPreference::Named(name) => {
            let name = name.to_lowercase();
            Box::new(move |info| {
                info.name.to_lowercase().contains(&name)
                    || info.driver.to_lowercase().contains(&name)
            })
        }
    };
    let adapters = instance.enumerate_adapters(wgpu::Backends::all()).await;
    adapters
        .into_iter()
        .find(|a| surface.is_none_or(|s| a.is_surface_supported(s)) && matches(&a.get_info()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preferences_parse_from_text() {
        let parse = |s: &str| s.parse::<AdapterPreference>().unwrap();
        assert_eq!(parse("auto"), AdapterPreference::Auto);
        assert_eq!(parse("software"), AdapterPreference::Software);
        assert_eq!(parse("llvmpipe"), AdapterPreference::Named("llvmpipe".to_owned()));
    }
}
