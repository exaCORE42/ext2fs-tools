pub(crate) mod structures;

/// write all integers in a list to a [`Write`](std::io::Write) object in little endian format
#[macro_export]
macro_rules! write_le_ints{
    ($writer:ident, [$($id:expr),*]) => {
        $(
            $writer.write_all(&$id.to_le_bytes())?;
        )*
    };
}
