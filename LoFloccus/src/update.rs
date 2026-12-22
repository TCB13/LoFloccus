//! Looking for a newer release on GitHub, and installing it over this one.
//! Both block, so call them from a thread of their own.

use std::fmt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use self_update::backends::github::{Update, UpdateBuilder};

use crate::VERSION;

const OWNER: &str = "TCB13";
const REPOSITORY: &str = "LoFloccus";
const NAME: &str = "LoFloccus";
/// Attached to every release by the release workflow.
const CHECKSUMS: &str = "SHA256SUMS.txt";

/// Where the user can get a release by hand.
pub const DOWNLOAD_PAGE: &str = "https://github.com/TCB13/LoFloccus/releases/latest";

/// Which kind of release package is installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Windows,
    MacOs,
    Linux,
}

impl Platform {
    pub const CURRENT: Self = if cfg!(windows) {
        Self::Windows
    } else if cfg!(target_os = "macos") {
        Self::MacOs
    } else {
        Self::Linux
    };

    /// The release file for `version`, without its extension.
    fn package_stem(self, version: &str) -> String {
        let arch = if cfg!(target_arch = "aarch64") {
            "arm64"
        } else {
            "x64"
        };
        // Release names have dashes, no dots.
        let version = version.replace('.', "-");
        match self {
            Self::Windows => format!("{NAME}-{version}-Win-{arch}"),
            // One program for both kinds of Mac.
            Self::MacOs => format!("{NAME}-{version}-macOS"),
            Self::Linux => format!("{NAME}-{version}-Linux-{arch}"),
        }
    }

    /// The release file for `version`.
    pub fn package(self, version: &str) -> String {
        let extension = match self {
            Self::Linux => "tar.gz",
            Self::Windows | Self::MacOs => "zip",
        };
        format!("{}.{extension}", self.package_stem(version))
    }
}

#[derive(Debug)]
pub enum InstallError {
    /// This copy cannot be replaced where it is; it has to be done by hand.
    CannotReplace(PathBuf),
    Failed(String),
}

impl fmt::Display for InstallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CannotReplace(path) => write!(
                f,
                "LoFloccus cannot replace itself at {}. Please download the new version by hand.",
                path.display()
            ),
            Self::Failed(reason) => write!(f, "Could not install the update: {reason}"),
        }
    }
}

impl std::error::Error for InstallError {}

impl From<self_update::Error> for InstallError {
    fn from(error: self_update::Error) -> Self {
        match error {
            self_update::Error::InstallPathNotWritable { path, .. } => Self::CannotReplace(path),
            error => Self::Failed(error.to_string()),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Updater {
    /// GitHub's API, unless a test stands in for it.
    pub api_url: Option<String>,
    pub current_version: String,
    /// The file that is running.
    pub program: PathBuf,
    pub platform: Platform,
}

impl Updater {
    pub fn new(program: PathBuf) -> Self {
        Self {
            api_url: None,
            current_version: VERSION.to_owned(),
            program,
            platform: Platform::CURRENT,
        }
    }

    fn builder(&self) -> UpdateBuilder {
        let mut builder = Update::configure();
        builder
            .repo_owner(OWNER)
            .repo_name(REPOSITORY)
            .bin_name(NAME)
            .current_version(&self.current_version)
            // No questions on a console that is not there.
            .unattended();
        if let Some(url) = &self.api_url {
            builder.api_base_url(url);
        }
        builder
    }

    /// The version of the newest published release, if it is newer than this.
    pub fn check(&self) -> Result<Option<String>, self_update::Error> {
        // GitHub's "latest release", which is never a draft or a pre-release.
        // (`Update::is_update_available` reads the whole list instead.)
        let releases = self
            .builder()
            .timeout(Duration::from_secs(30))
            .build()?
            .get_latest_release()?;
        if !releases.is_update_available()? {
            return Ok(None);
        }
        let latest = releases.into_iter().next();
        Ok(latest.map(|release| release.version().to_owned()))
    }

    /// Downloads the release `version`, checks it against the published
    /// checksums and puts it in place of the running program, which carries on
    /// until it is restarted.
    pub fn install(&self, version: &str) -> Result<(), InstallError> {
        let mut builder = self.builder();
        let wanted = self.platform.package(version);
        builder
            // Exactly what was offered, not whatever is newest by now.
            .release_tag(version)
            .asset_matcher(move |assets| {
                assets.iter().find(|asset| asset.name() == wanted).cloned()
            })
            .checksum_from_asset(CHECKSUMS)
            .check_install_path_writable(true);

        match self.platform {
            Platform::Windows => {
                builder
                    .bin_install_path(&self.program)
                    .bin_path_in_archive(format!("{NAME}.exe"));
            }
            Platform::Linux => {
                let folder = self.platform.package_stem(version);
                builder
                    .bin_install_path(&self.program)
                    .bin_path_in_archive(format!("{folder}/{NAME}"));
            }
            // The whole app is swapped, so that its parts stay in step.
            Platform::MacOs => {
                let app = app_bundle(&self.program)
                    .ok_or_else(|| InstallError::CannotReplace(self.program.clone()))?;
                builder
                    .bundle_path_in_archive(format!("{NAME}.app"))
                    .bundle_install_path(app);
            }
        }

        builder.build()?.update()?;
        Ok(())
    }
}

/// The `.app` folder that `program` is inside of.
fn app_bundle(program: &Path) -> Option<&Path> {
    // LoFloccus.app/Contents/MacOS/LoFloccus
    program
        .ancestors()
        .nth(3)
        .filter(|folder| folder.extension().is_some_and(|ext| ext == "app"))
}
