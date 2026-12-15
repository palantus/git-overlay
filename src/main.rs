#![windows_subsystem = "windows"]
use std::path::Path;
use std::process::{self, Command as ProcessCommand};

mod config;
mod watcher;

use config::{read_config, Config};
use iced::{
    widget::{button, column, row, text, Column, Container},
    window, Application, Command, Padding, Settings, Subscription, Theme,
};

#[derive(Debug, Clone)]
pub enum Message {
    Refresh,
    ReposRefreshed(Vec<Repo>),
    Quit,
    Lazygit(String),
}

fn main() -> iced::Result {
    let settings = Settings {
        window: window::Settings {
            size: iced::Size::new(450.0, 270.0),
            resizable: true,
            decorations: true,
            // position: window::Position::SpecificWith(())
            ..Default::default()
        },
        ..Default::default()
    };
    RustUI::run(settings)
}

#[derive(Debug, Default, Clone)]
pub struct Repo {
    pub name: String,
    pub branch: String,
    pub num_changes: i32,
}

struct RustUI {
    theme: Theme,
    config: Config,
    repos: Vec<Repo>,
    watch_paths: Vec<std::path::PathBuf>,
    refreshing: bool,
    refresh_pending: bool,
}

impl RustUI {
    fn request_refresh(&mut self) -> Command<Message> {
        if self.refreshing {
            self.refresh_pending = true;
            return Command::none();
        }

        self.refreshing = true;
        let root = self.config.rootpath.clone();
        let repos = self.config.repos.clone();
        let (sender, receiver) = iced::futures::channel::oneshot::channel();

        std::thread::spawn(move || {
            let _ = sender.send(collect_repos(&root, &repos));
        });

        Command::perform(
            async move { receiver.await.unwrap_or_default() },
            Message::ReposRefreshed,
        )
    }

    fn open_lazygit(&mut self, repo: &str) {
        let path = Path::new(&self.config.rootpath);
        let path = path.join(repo);

        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NEW_CONSOLE: u32 = 0x00000010;

            let _ = ProcessCommand::new("lazygit")
                .current_dir(path)
                .creation_flags(CREATE_NEW_CONSOLE)
                .spawn();
        }

        #[cfg(not(windows))]
        {
            let _ = ProcessCommand::new("lazygit").current_dir(path).spawn();
        }
    }
}

impl Application for RustUI {
    type Executor = iced::executor::Default;
    type Message = Message;
    type Theme = Theme;
    type Flags = ();

    fn new(_flags: ()) -> (Self, Command<Message>) {
        let config = read_config().expect("No config file found");
        let watch_paths = config
            .repos
            .iter()
            .map(|repo| Path::new(&config.rootpath).join(repo))
            .collect();
        let repos = config
            .repos
            .iter()
            .cloned()
            .map(|name| Repo {
                name,
                branch: String::new(),
                num_changes: 0,
            })
            .collect();

        let mut ui = Self {
            theme: Theme::Dark,
            config,
            repos,
            watch_paths,
            refreshing: false,
            refresh_pending: false,
        };
        let command = ui.request_refresh();
        (ui, command)
    }

    fn title(&self) -> String {
        String::from("Git overlay")
    }

    fn theme(&self) -> Theme {
        self.theme.clone()
    }

    fn update(&mut self, message: Self::Message) -> Command<Message> {
        match message {
            Message::Refresh => self.request_refresh(),
            Message::ReposRefreshed(repos) => {
                self.repos = repos;
                self.refreshing = false;
                if self.refresh_pending {
                    self.refresh_pending = false;
                    self.request_refresh()
                } else {
                    Command::none()
                }
            }
            Message::Quit => {
                process::exit(0);
            }
            Message::Lazygit(repo) => {
                self.open_lazygit(&repo);
                Command::none()
            }
        }
    }

    fn subscription(&self) -> Subscription<Message> {
        watcher::subscription(self.watch_paths.clone()).map(|()| Message::Refresh)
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

fn collect_repos(root: &str, repos: &[String]) -> Vec<Repo> {
    std::thread::scope(|scope| {
        let tasks: Vec<_> = repos
            .iter()
            .map(|repo| {
                let repo = repo.clone();
                let root = root.to_owned();
                scope.spawn(move || {
                    let (branch, num_changes) = refresh_status(&root, &repo);
                    Repo {
                        name: repo,
                        branch,
                        num_changes,
                    }
                })
            })
            .collect();

        tasks
            .into_iter()
            .map(|task| task.join().unwrap_or_default())
            .collect()
    })
}

fn refresh_status(root: &str, repo: &str) -> (String, i32) {
    let path = Path::new(root).join(repo);
    let mut command = ProcessCommand::new("git");
    command.current_dir(path).args([
        "--no-optional-locks",
        "status",
        "--porcelain=v1",
        "--branch",
    ]);

    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x08000000;
        command.creation_flags(CREATE_NO_WINDOW);
    }

    let output = command.output();

    let Ok(output) = output else {
        return (String::new(), 0);
    };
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
        assert_eq!(
            parse_status("## feature/update\n M one.rs\n?? two.rs\n"),
            ("feature/update".into(), 2)
        );
    }

    #[test]
    fn handles_detached_head_and_clean_repo() {
        assert_eq!(parse_status("## HEAD (no branch)\n"), ("HEAD".into(), 0));
    }
}
