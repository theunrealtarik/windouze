use std::path::Path;

use lib::types::ImageIndex;
use lib::wim::{AccessFlags, ExportFlags, Wim, WimCompression};

// Retained for a future mount demo; the current WIM API has no public unmount method.
#[allow(dead_code)]
const TESTING_MOUNT_DIR: &str = "Y:\\Code\\windouze\\.lab\\mount";
const TESTING_RESULT_DIR: &str = "Y:\\Code\\windouze\\.lab\\result";
const TESTING_IMAGE_PATH: &str = "Y:\\Code\\windouze\\.lab\\extracted\\sources\\install.wim";

// Set to Some(index) to export one image; None keeps the example read-only.
const EXPORT_IMAGE_INDEX: Option<u32> = Some(6);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let temp_dir = tempfile::tempdir()?;
    let wim = Wim::open_file(
        TESTING_IMAGE_PATH,
        temp_dir.path(),
        AccessFlags::GENERIC_READ,
    )?;
    let image_count = wim.image_count();

    println!("Image count: {image_count}");
    match wim.get_boot_index()? {
        Some(index) => println!("Boot image index: {index}"),
        None => println!("Boot image index: none"),
    }

    for index in 1..=image_count {
        let image = wim.load_image(index)?;
        let metadata = image.get_loaded_info()?;
        let windows = metadata.windows.as_ref();
        let edition = windows
            .and_then(|windows| {
                windows
                    .edition_id
                    .as_deref()
                    .or(windows.product_name.as_deref())
            })
            .unwrap_or("<unknown>");

        println!(
            "Image {index}: name={}, description={}, Windows edition={edition}",
            metadata.name.as_deref().unwrap_or("<unnamed>"),
            metadata.description.as_deref().unwrap_or("<none>"),
        );
    }

    if let Some(index) = EXPORT_IMAGE_INDEX {
        if index == 0 {
            return Err("EXPORT_IMAGE_INDEX must be greater than zero".into());
        }

        std::fs::create_dir_all(TESTING_RESULT_DIR)?;
        let destination =
            Path::new(TESTING_RESULT_DIR).join(format!("install-image-{index}-lzx.wim"));
        let result = wim.export_image(
            ImageIndex::new(index),
            &destination,
            temp_dir.path(),
            WimCompression::Lzx,
            ExportFlags::empty(),
        )?;

        println!(
            "Exported source image {} as destination image {} to {}",
            result.source_index(),
            result.destination_index(),
            destination.display(),
        );
    }

    Ok(())
}

#[cfg(test)]
#[path = "./test/mod.rs"]
mod tests;
