use std::{env, ffi::OsString, os::unix::process::CommandExt, process::Command};

const USAGE: &str = "Usage: mnemosyne-desktop [--display-backend auto|wayland|x11]";

#[derive(Debug, PartialEq, Eq)]
enum Launch {
    Auto,
    Wayland,
    X11,
    Help,
}

impl Launch {
    fn parse(args: &[OsString]) -> Option<Self> {
        match args {
            [] => Some(Self::Auto),
            [help] if help == "--help" || help == "-h" => Some(Self::Help),
            [option, value] if option == "--display-backend" => match value.to_str()? {
                "auto" => Some(Self::Auto),
                "wayland" => Some(Self::Wayland),
                "x11" => Some(Self::X11),
                _ => None,
            },
            _ => None,
        }
    }

    fn hidden_display_variables(&self) -> &[&str] {
        match self {
            Self::Wayland => &["DISPLAY"],
            Self::X11 => &["WAYLAND_DISPLAY", "WAYLAND_SOCKET"],
            Self::Auto | Self::Help => &[],
        }
    }
}

pub fn select() {
    let args: Vec<_> = env::args_os().skip(1).collect();
    match Launch::parse(&args) {
        Some(Launch::Auto) => {}
        Some(Launch::Help) => {
            println!("{USAGE}");
            std::process::exit(0);
        }
        Some(launch) => {
            let error = env::current_exe().map_or_else(
                |error| error,
                |executable| {
                    // Start Winit with the selected display environment before Iced spawns threads.
                    let mut command = Command::new(executable);
                    for variable in launch.hidden_display_variables() {
                        command.env_remove(variable);
                    }
                    command.exec()
                },
            );
            eprintln!("Could not start MNEMOSYNE with the selected display backend. {error}");
            std::process::exit(1);
        }
        None => {
            eprintln!("{USAGE}");
            std::process::exit(2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn display_selection_is_explicit_and_leaves_default_detection_intact() {
        let parse =
            |args: &[&str]| Launch::parse(&args.iter().map(OsString::from).collect::<Vec<_>>());
        assert_eq!(parse(&[]), Some(Launch::Auto));
        assert_eq!(parse(&["--display-backend", "auto"]), Some(Launch::Auto));
        assert_eq!(
            parse(&["--display-backend", "wayland"]),
            Some(Launch::Wayland)
        );
        assert_eq!(parse(&["--display-backend", "x11"]), Some(Launch::X11));
        assert_eq!(parse(&["--help"]), Some(Launch::Help));
        assert_eq!(parse(&["--display-backend"]), None);
        assert_eq!(parse(&["--display-backend", "wgpu"]), None);
        assert!(Launch::Auto.hidden_display_variables().is_empty());
        assert_eq!(Launch::Wayland.hidden_display_variables(), ["DISPLAY"]);
        assert_eq!(
            Launch::X11.hidden_display_variables(),
            ["WAYLAND_DISPLAY", "WAYLAND_SOCKET"]
        );
    }
}
