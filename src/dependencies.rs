use std::{env, fs::{self, File}, io::{self, ErrorKind::NotFound, Write}, path::PathBuf, sync::LazyLock};

use eros::{IntoUnion, ReshapeUnion};
use reqwest::{Url, blocking::Client, header::ETAG};
use serde::{Serialize, Deserialize};
use flate2::read::GzDecoder;
use tar::Archive;

use crate::config::ProjectConfig;

static REPO_STATE_SUBDIR: &str = "repo";

static PALM_STATE_DIR: LazyLock<PathBuf> = LazyLock::new(|| {
    let dir =
    match env::var_os("PALM_STATE_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => 
            xdg::BaseDirectories::with_prefix("palm")
            .get_data_home()
            .expect("You have no $HOME, congratulations. Please file a bug report."),
    };

    fs::create_dir_all(&dir)
        .expect("could not create the global palm state directory");
    fs::create_dir_all(dir.join(REPO_STATE_SUBDIR))
        .expect("could not create the global palm state directory");

    dir
});

static CLIENT: LazyLock<Client> = LazyLock::new(Client::new);

#[derive(Debug, Serialize, Deserialize)]
struct RepoEntry {
    name: String,
    url: String,
    etag: Box<[u8]>,
}

impl RepoEntry {
    fn check_for_update(&self) -> eros::Result<bool, (url::ParseError,)> {
        let url = Url::parse(&self.url)
            .union()?
            .join("index.tar.gz")
            .union()?;

        let Ok(response) = CLIENT.head(url).send()
            else { return Ok(false) };

        if !response.status().is_success() {
            eprintln!("Warning: could not reach repository \"{}\" ({})", self.name, self.url);
            return Ok(false);
        }

        let Some(server_etag) = response.headers().get(ETAG)
        else {
            eprintln!("Warning: repository \"{}\" ({}) does not support etag", self.name, self.url);
            return Ok(false)
        };

        Ok(server_etag.as_bytes() != &*self.etag)
    }

    fn update(&mut self) -> eros::Result<(), (url::ParseError, reqwest::Error, io::Error)> {
        let url = Url::parse(&self.url)
            .union()?
            .join("index.tar.gz")
            .union()?;

        let response = CLIENT.get(url).send().union()?;

        let maybe_server_etag = response.headers().get(ETAG).cloned();

        let contents_tgz = response.bytes().union()?;
        let content_tar = GzDecoder::new(&contents_tgz[..]);
        let mut contents = Archive::new(content_tar);

        let local_repo = PALM_STATE_DIR.join(REPO_STATE_SUBDIR).join(&self.name);
        contents.unpack(local_repo).union()?;

        if let Some(server_etag) = maybe_server_etag {
            self.etag = server_etag.as_bytes().into();
        }

        Ok(())
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct GlobalState {
    repos: Vec<RepoEntry>,
}

impl Default for GlobalState {
    fn default() -> Self { 
        Self {
            repos: vec![RepoEntry {
                name: "opam-default".to_string(),
                url: "https://opam.ocaml.org/".to_string(),
                etag: Box::new([]),
            }]
        }
    }
}

pub fn check_and_refetch_repos() -> eros::Result<(), (io::Error, url::ParseError, serde_json::Error, reqwest::Error)> {
    let state_file_path = PALM_STATE_DIR.join("state.json");
    let mut state: GlobalState =
    match File::open(&state_file_path) {
        Ok(file) => serde_json::from_reader(file).union()?,
        Err(e) if e.kind() == NotFound => GlobalState::default(),
        err => err.map(|_| unreachable!()).union()?,
    };

    for repo in &mut state.repos {
        if repo.check_for_update().widen()? {
            eprint!("Repository \"{}\" ({}) was changed, updating... ", repo.name, repo.url);
            io::stdout().flush().union()?;
            match repo.update().widen() {
                Ok(()) => eprintln!("Done!"),
                err => { eprintln!("Failed!"); err? },
            };
            
        } 
    }

    let mut state_file = File::create(&state_file_path).union()?;
    serde_json::to_writer_pretty(&mut state_file, &state).union()?;

    Ok(())
}

fn resolve_dependencies(_config: &ProjectConfig) -> eros::Result<(), (io::Error, url::ParseError, serde_json::Error, reqwest::Error)> {
    check_and_refetch_repos()?;

    Ok(())
}