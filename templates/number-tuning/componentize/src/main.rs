use std::{env, fs};
use wit_component::ComponentEncoder;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args_os().skip(1);
    let module = fs::read(args.next().ok_or("missing module")?)?;
    let bytes = ComponentEncoder::default()
        .module(&module)?
        .validate(true)
        .encode()?;
    fs::write(args.next().ok_or("missing output")?, bytes)?;
    Ok(())
}
