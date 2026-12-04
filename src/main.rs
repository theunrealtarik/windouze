use lib::dism;

static TESTING_WINDOWS_IMAGE: &str = "Y:\\Code\\windouze\\.iso\\extracted\\sources\\install.wim";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    for image in dism::list_image_indexes(TESTING_WINDOWS_IMAGE)? {
        println!("Image: {:#?}", image);
    }

    Ok(())
}
