use hterminal_core::TerminalProfile;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct DiscoveredShell {
    pub id: String,
    pub name: String,
    pub executable: String,
    pub arguments: Vec<String>,
}

impl DiscoveredShell {
    pub fn into_profile(self, working_directory: String, is_default: bool) -> TerminalProfile {
        TerminalProfile {
            id: self.id,
            name: self.name,
            command_line: self.executable,
            arguments: self.arguments,
            working_directory,
            startup_command: None,
            env: BTreeMap::new(),
            is_default,
        }
    }
}

pub fn discover_shells() -> Vec<DiscoveredShell> {
    let mut shells = Vec::new();

    #[cfg(unix)]
    {
        let candidates = [
            ("bash", "Bash", &["/bin/bash", "/usr/bin/bash"][..]),
            ("zsh", "Zsh", &["/bin/zsh", "/usr/bin/zsh"][..]),
            ("fish", "Fish", &["/usr/bin/fish", "/opt/homebrew/bin/fish"][..]),
            ("sh", "POSIX sh", &["/bin/sh", "/usr/bin/sh"][..]),
        ];

        for (id, name, paths) in candidates {
            if let Some(found) = paths.iter().find(|p| Path::new(p).is_file()) {
                shells.push(DiscoveredShell {
                    id: id.to_string(),
                    name: name.to_string(),
                    executable: (*found).to_string(),
                    arguments: if id == "sh" { vec![] } else { vec!["-l".to_string()] },
                });
            }
        }
    }

    #[cfg(windows)]
    {
        let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
        let candidates = [
            ("pwsh", "PowerShell 7", r"C:\Program Files\PowerShell\7\pwsh.exe", vec!["-NoLogo"]),
            ("powershell", "Windows PowerShell", &format!(r"{sys_root}\System32\WindowsPowerShell\v1.0\powershell.exe"), vec!["-NoLogo"]),
            ("cmd", "Command Prompt", &format!(r"{sys_root}\System32\cmd.exe"), vec![]),
            ("git-bash", "Git Bash", r"C:\Program Files\Git\bin\bash.exe", vec!["--login", "-i"]),
            ("wsl", "WSL", &format!(r"{sys_root}\System32\wsl.exe"), vec![]),
        ];

        for (id, name, path, args) in candidates {
            if Path::new(path).is_file() {
                shells.push(DiscoveredShell {
                    id: id.to_string(),
                    name: name.to_string(),
                    executable: path.to_string(),
                    arguments: args.into_iter().map(String::from).collect(),
                });
            }
        }
    }

    shells
}

pub fn default_shell() -> DiscoveredShell {
    if let Ok(env_shell) = std::env::var("SHELL") {
        if !env_shell.trim().is_empty() && Path::new(&env_shell).is_file() {
            let name = Path::new(&env_shell)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Shell")
                .to_string();
            return DiscoveredShell {
                id: name.to_lowercase(),
                name,
                executable: env_shell,
                arguments: vec![],
            };
        }
    }

    discover_shells().into_iter().next().unwrap_or_else(|| {
        #[cfg(unix)]
        {
            DiscoveredShell {
                id: "sh".to_string(),
                name: "POSIX sh".to_string(),
                executable: "/bin/sh".to_string(),
                arguments: vec![],
            }
        }
        #[cfg(windows)]
        {
            DiscoveredShell {
                id: "cmd".to_string(),
                name: "Command Prompt".to_string(),
                executable: "cmd.exe".to_string(),
                arguments: vec![],
            }
        }
    })
}
