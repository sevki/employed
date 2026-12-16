//! Local signals that a device may be managed by an organization.
//!
//! These signals do not establish device ownership or prove that a device is
//! currently managed. See the crate README for platform-specific limitations.

use std::io;

/// The platform-specific signal observed on this device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeviceSignal {
    /// The enrollment status reported by macOS `profiles`.
    MacOs {
        enrolled: bool,
        server: Option<String>,
    },
    /// The MDM discovery URL reported by Windows `dsregcmd`.
    Windows { mdm_url: Option<String> },
    /// Whether the standard Fleet agent configuration file exists on Linux.
    Linux { fleet_config_present: bool },
}

/// Inspect the current device without reading any enrollment credentials.
///
/// Errors include unavailable commands, failed commands, unrecognized output,
/// and filesystem access errors. Unsupported platforms return an error.
pub fn device_signal() -> io::Result<DeviceSignal> {
    #[cfg(target_os = "macos")]
    {
        let output = command_output("/usr/bin/profiles", &["status", "-type", "enrollment"])?;
        parse_macos(&output)
    }
    #[cfg(target_os = "windows")]
    {
        let root = std::env::var_os("SystemRoot")
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "SystemRoot is not set"))?;
        let executable = std::path::PathBuf::from(root)
            .join("System32")
            .join("dsregcmd.exe");
        let output = command_output(&executable, &["/status"])?;
        parse_windows(&output)
    }
    #[cfg(target_os = "linux")]
    {
        fleet_config(std::path::Path::new("/etc/default/orbit"))
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "unsupported platform",
        ))
    }
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn command_output(program: impl AsRef<std::ffi::OsStr>, args: &[&str]) -> io::Result<String> {
    let output = std::process::Command::new(program).args(args).output()?;
    if !output.status.success() {
        return Err(io::Error::other("device management status command failed"));
    }
    String::from_utf8(output.stdout).map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))
}

#[cfg(any(target_os = "macos", test))]
fn parse_macos(output: &str) -> io::Result<DeviceSignal> {
    let mut enrolled = None;
    let mut server = None;
    for line in output.lines() {
        if let Some((key, value)) = line.split_once(':') {
            let value = value.trim();
            match key.trim() {
                "MDM enrollment" => {
                    enrolled = match value {
                        "No" => Some(false),
                        "Yes" | "Yes (User Approved)" => Some(true),
                        _ => None,
                    };
                }
                "MDM server" if !value.is_empty() => server = Some(value.to_owned()),
                _ => {}
            }
        }
    }
    enrolled
        .map(|enrolled| DeviceSignal::MacOs { enrolled, server })
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "unrecognized profiles output"))
}

#[cfg(any(target_os = "windows", test))]
fn parse_windows(output: &str) -> io::Result<DeviceSignal> {
    let mut recognized = false;
    let mut mdm_url = None;
    for line in output.lines() {
        if let Some((key, value)) = line.split_once(':') {
            match key.trim() {
                "MdmUrl" => {
                    recognized = true;
                    let value = value.trim();
                    if !value.is_empty() {
                        mdm_url = Some(value.to_owned());
                    }
                }
                "AzureAdJoined" | "DomainJoined" => recognized = true,
                _ => {}
            }
        }
    }
    if recognized {
        Ok(DeviceSignal::Windows { mdm_url })
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "unrecognized dsregcmd output",
        ))
    }
}

#[cfg(any(target_os = "linux", test))]
fn fleet_config(path: &std::path::Path) -> io::Result<DeviceSignal> {
    match std::fs::metadata(path) {
        Ok(metadata) if metadata.is_file() => Ok(DeviceSignal::Linux {
            fleet_config_present: true,
        }),
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Fleet configuration is not a file",
        )),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(DeviceSignal::Linux {
            fleet_config_present: false,
        }),
        Err(err) => Err(err),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn macos_enrollment_and_server() {
        assert_eq!(
            parse_macos("Enrolled via DEP: Yes\nMDM enrollment: Yes (User Approved)\nMDM server: https://mdm.example.com:443\n").unwrap(),
            DeviceSignal::MacOs { enrolled: true, server: Some("https://mdm.example.com:443".into()) }
        );
        assert_eq!(
            parse_macos("MDM enrollment: No\n").unwrap(),
            DeviceSignal::MacOs {
                enrolled: false,
                server: None
            }
        );
        assert!(parse_macos("MDM enrollment: Unknown\n").is_err());
        assert!(parse_macos("").is_err());
    }

    #[test]
    fn windows_mdm_url_is_optional() {
        assert_eq!(
            parse_windows(
                "  AzureAdJoined : YES\r\n  MdmUrl : https://mdm.example.com:443/path\r\n"
            )
            .unwrap(),
            DeviceSignal::Windows {
                mdm_url: Some("https://mdm.example.com:443/path".into())
            }
        );
        assert_eq!(
            parse_windows("AzureAdJoined : NO\nMdmUrl : \n").unwrap(),
            DeviceSignal::Windows { mdm_url: None }
        );
        assert_eq!(
            parse_windows("DomainJoined : NO\n").unwrap(),
            DeviceSignal::Windows { mdm_url: None }
        );
        assert!(parse_windows("unexpected output").is_err());
    }

    #[test]
    fn linux_checks_metadata_without_reading_credentials() {
        let path = std::env::temp_dir().join(format!("employed-test-{}", std::process::id()));
        std::fs::create_dir(&path).unwrap();
        let config = path.join("orbit");
        assert_eq!(
            fleet_config(&config).unwrap(),
            DeviceSignal::Linux {
                fleet_config_present: false
            }
        );
        std::fs::write(&config, b"").unwrap();
        assert_eq!(
            fleet_config(&config).unwrap(),
            DeviceSignal::Linux {
                fleet_config_present: true
            }
        );
        assert!(fleet_config(&path).is_err());
        std::fs::remove_file(config).unwrap();
        std::fs::remove_dir(path).unwrap();
    }
}
