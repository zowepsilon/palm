use std::{env, fs::{self, File}, io::{self, ErrorKind::NotFound, Write}, path::PathBuf, sync::LazyLock};

use eros::{IntoUnion, ReshapeUnion};
use reqwest::{Url, blocking::Client, header::ETAG};
use serde::{Serialize, Deserialize};
use flate2::read::GzDecoder;
use tar::Archive;

pub(super) static REPO_STATE_SUBDIR: &str = "repo";

pub(super) static PALM_STATE_DIR: LazyLock<PathBuf> = LazyLock::new(|| {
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
pub(super) struct RepoEntry {
    pub(super) name: String,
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
        let local_repo = PALM_STATE_DIR.join(REPO_STATE_SUBDIR).join(&self.name);

        match fs::remove_dir_all(&local_repo) {
            Ok(()) => (),
            Err(e) if e.kind() == NotFound => (),
            Err(e) => return Err(e).union(),
        };

        let url = Url::parse(&self.url)
            .union()?
            .join("index.tar.gz")
            .union()?;

        let response = CLIENT.get(url).send().union()?;

        let maybe_server_etag = response.headers().get(ETAG).cloned();

        let contents_tgz = response.bytes().union()?;
        let content_tar = GzDecoder::new(&contents_tgz[..]);
        let mut contents = Archive::new(content_tar);

        contents.unpack(local_repo).union()?;

        if let Some(server_etag) = maybe_server_etag {
            self.etag = server_etag.as_bytes().into();
        }

        Ok(())
    }
}

impl RepoEntry {
    fn opam_default() -> Self {
        Self {
            name: "opam-default".to_string(),
            url: "https://opam.ocaml.org/".to_string(),
            etag: Box::new([]),
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
pub struct GlobalState {
    pub(super) repos: Vec<RepoEntry>,
}

impl Default for GlobalState {
    fn default() -> Self { 
        Self {
            repos: vec![RepoEntry::opam_default()]
        }
    }
}

impl GlobalState {
    pub fn read_from_disk() -> eros::Result<Self, (serde_json::Error, io::Error)> {
        let state_file_path = PALM_STATE_DIR.join("state.json");
        match File::open(&state_file_path) {
            Ok(file) => serde_json::from_reader(file).union(),
            Err(e) if e.kind() == NotFound => Ok(GlobalState::default()),
            Err(e) => return Err(e).union()?,
        }
    }

    pub fn save_to_disk(&mut self) -> eros::Result<(), (serde_json::Error, io::Error)> {
        let state_file_path = PALM_STATE_DIR.join("state.json");
        let mut state_file = File::create(&state_file_path).union()?;
        serde_json::to_writer_pretty(&mut state_file, self).union()?;

        Ok(())
    }

    pub fn refetch_repos(&mut self, force: bool) -> eros::Result<(), (url::ParseError, io::Error, reqwest::Error)> {
        for repo in &mut self.repos {
            if force || repo.check_for_update().widen()? {
                eprint!("Repository \"{}\" ({}) was changed, updating... ", repo.name, repo.url);
                io::stdout().flush().union()?;
                match repo.update().widen() {
                    Ok(()) => eprintln!("Done!"),
                    err => { eprintln!("Failed!"); err? },
                };
            } 
        }

        Ok(())
    }
}
