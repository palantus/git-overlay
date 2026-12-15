# Git Overlay

A small GUI that displays the branch and number of changed files for configured Git repositories.

## Run locally

This project uses a Nix flake to provide its Rust development environment.

1. Open a terminal in the project directory.
2. Enter the development shell:

   ```sh
   nix develop
   ```

3. Build and launch the GUI:

   ```sh
   cargo run
   ```

The first run compiles the application and may take a little while. Subsequent runs reuse the build. While inside the development shell, run `cargo run` again whenever you want to open the GUI.

## Configure repositories

Before launching, edit `config.toml` in the project directory:

```toml
rootpath = 'C:/path/to/your/repos'
repos = ['RepoOne', 'RepoTwo']
```

Set `rootpath` to the directory containing the repositories and list each repository's folder name in `repos`. For example, if a repository is at `D:\dev\repos\RepoOne`, use `rootpath = 'D:/dev/repos'` and include `'RepoOne'` in the list. Use paths that exist on the machine where the GUI is running.

The checked-in configuration is specific to its original development environment; update `rootpath` and the repository names for your machine, including the D365FO developer Windows VM.

## Refresh

Use the **Refresh** button in the GUI to update repository status. Status checks run concurrently across configured repositories.
