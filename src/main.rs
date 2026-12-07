use std::{io, path::PathBuf};

use lib::dism::runtime::DISM;
use lib::dism::runtime::{
    DismLogLevel::ErrorsWarningsAndInfo, ImageCommitFlags, ImageMountFlags, ImageUnmountAction,
};
use lib::types::ImageIndex;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    let image_path = args.next().map(PathBuf::from).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: windouze <image-file.wim> <empty-mount-directory> [image-index]",
        )
    })?;
    let mount_path = args.next().map(PathBuf::from).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: windouze <image-file.wim> <empty-mount-directory> [image-index]",
        )
    })?;
    let image_index = args
        .next()
        .map(|value| value.to_string_lossy().parse::<u32>())
        .transpose()?
        .unwrap_or(1);
    if image_index == 0 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "image index must be greater than zero",
        )
        .into());
    }

    std::fs::create_dir_all(&mount_path)?;
    let mut mount_contents = std::fs::read_dir(&mount_path)?;
    if mount_contents.next().transpose()?.is_some() {
        return Err(
            io::Error::new(io::ErrorKind::InvalidInput, "mount directory must be empty").into(),
        );
    }

    let runtime = DISM::initialize(ErrorsWarningsAndInfo, None, None)?;
    let mut mounted = runtime.mount_image(
        &image_path,
        &mount_path,
        ImageIndex::new(image_index),
        ImageMountFlags::READ_WRITE,
    )?;

    {
        let session = mounted.start_session(None, None)?;
        session.commit_image(ImageCommitFlags::empty())?;
    }

    // The session has already committed; discard on unmount to avoid a second commit.
    mounted.unmount(ImageUnmountAction::Discard)?;

    Ok(())
}

#[cfg(test)]
#[path = "./test/mod.rs"]
mod tests;
