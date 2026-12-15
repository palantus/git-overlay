#![windows_subsystem = "windows"]
use std::path::Path;
use std::process;
use std::process::Command;

use config::{read_config, Config};
use iced::{
    widget::{button, column, row, text, Column, Container}, window, Padding, Sandbox, Settings, Theme
};
mod config;

#[derive(Debug, Clone)]
pub enum Message {
    Refresh,
    Quit,
    Lazygit(String),
}

fn main() -> iced::Result {
    let settings = Settings {
        window: window::Settings {
            size: iced::Size::new(450.0,270.0),
            resizable: true,
            decorations: true,
            // position: window::Position::SpecificWith(())
            ..Default::default()
        },
        ..Default::default()
    };
    RustUI::run(settings)
}

#[derive(Default, Clone)]
pub struct Repo {
    pub name: String,
    pub branch: String,
    pub num_changes: i32,
}

struct RustUI {
    theme: Theme,
    config: Config,
    repos: Vec<Repo>,
}

impl RustUI {
    fn refresh_repos(&mut self) {
        let root = &self.config.rootpath;
        self.repos = std::thread::scope(|scope| {
            let tasks: Vec<_> = self.config
                .repos
                .iter()
                .map(|repo| {
                    let repo = repo.clone();
                    let root = root.clone();
                    scope.spawn(move || {
                        let (branch, num_changes) = refresh_status(&root, &repo);
                        Repo { name: repo, branch, num_changes }
                    })
                })
                .collect();
            tasks
                .into_iter()
                .map(|task| task.join().unwrap_or_default())
                .collect()
        });
    }

    fn open_lazygit(&mut self, repo: &str) {
        let path = Path::new(&self.config.rootpath);
        let path = path.join(repo);

        if cfg!(windows) {
            let mut command = Command::new("cmd");
            command.args(&["/C", "start", "lazygit"]);
            command.current_dir(path);
            let _ = command.spawn();
        } else {
            let _ = Command::new("lazygit").current_dir(path).spawn();
        }
    }
}


impl Sandbox for RustUI {
    type Message = Message;

    fn new() -> Self {
        let config = read_config().expect("No config file found");
        let repos = config
            .clone()
            .repos
            .into_iter()
            .map(|r| Repo {
                name: r,
                branch: String::new(),
                num_changes: 0,
            })
            .collect();

        let mut ui = Self {
            theme: Theme::Dark,
            config,
            repos,
        };

        ui.refresh_repos();

        return ui;
    }

    fn title(&self) -> String {
        String::from("Git overlay")
    }

    fn theme(&self) -> Theme {
        self.theme.clone()
    }

    fn update(&mut self, message: Self::Message) {
        match message {
            Message::Refresh => {
                self.refresh_repos();
            }
            Message::Quit => {
                process::exit(0);
            }
            Message::Lazygit(repo) => {
                self.open_lazygit(&repo);
            }
        }
    }

    fn view(&self) -> iced::Element<'_, Message> {
        let padding = Padding {
            top: 0.0,
            bottom: 0.0,
            left: 0.0,
            right: 20.0,
        };

        let repos = row![
            // Name
            self.repos
                .iter()
                .fold(Column::new().padding(padding), |col, repo| {
                    col.push(text(&repo.name).size(24))
                }),
            // Branch
            self.repos
                .iter()
                .fold(Column::new().padding(padding), |col, repo| {
                    col.push(text(&repo.branch).size(24))
                }),
            // Num changes
            self.repos
                .iter()
                .fold(Column::new().padding(padding), |col, repo| {
                    col.push(text(&repo.num_changes.to_string()).size(24))
                }),
            // Lazygit button
            self.repos
                .iter()
                .fold(Column::new().padding(padding), |col, repo| {
                    col.push(button("Lazygit").on_press(Message::Lazygit(repo.name.clone())))
                }),
        ];

        column![
            repos,
            Container::new(row![
                Container::new(button("Refresh").on_press(Message::Refresh)).padding(padding),
                Container::new(button("Quit").on_press(Message::Quit)).padding(padding),
            ])
            .padding(Padding {
                top: 10.0,
                right: 0.0,
                bottom: 0.0,
                left: 0.0
            }),
        ]
        .into()
    }
}

fn refresh_status(root: &str, repo: &str) -> (String, i32) {
    let path = Path::new(root).join(repo);
    let mut command = Command::new("git");
    command
        .current_dir(path)
        .args(["--no-optional-locks", "status", "--porcelain=v1", "--branch"]);

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    let output = command.output();

    let Ok(output) = output else { return (String::new(), 0) };
    if !output.status.success() {
        return (String::new(), 0);
    }
    parse_status(&String::from_utf8_lossy(&output.stdout))
}

fn parse_status(output: &str) -> (String, i32) {
    let mut lines = output.lines();
    let branch = lines
        .next()
        .and_then(|line| line.strip_prefix("## "))
        .unwrap_or_default()
        .split("...")
        .next()
        .unwrap_or_default()
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_owned();
    let num_changes = lines.filter(|line| !line.is_empty()).count() as i32;
    (branch, num_changes)
}

#[cfg(test)]
mod tests {
    use super::parse_status;

    #[test]
    fn parses_branch_and_changed_paths() {
        assert_eq!(parse_status("## feature/update\n M one.rs\n?? two.rs\n"), ("feature/update".into(), 2));
    }

    #[test]
    fn handles_detached_head_and_clean_repo() {
        assert_eq!(parse_status("## HEAD (no branch)\n"), ("HEAD".into(), 0));
    }
}
