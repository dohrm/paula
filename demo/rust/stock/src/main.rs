use std::io;

fn main() -> io::Result<()> {
    println!("Available stock = {}", available()?);
    Ok(())
}

fn available() -> io::Result<u32> {
    let count = storage::quantity("on-hand.txt")?;
    Ok(count.saturating_sub(storage::quantity("reserved.txt")?))
}
