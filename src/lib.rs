use crc::{CRC_32_ISCSI, Crc};

pub(crate) mod structures;

pub(crate) const CRC32C: Crc<u32> = Crc::<u32>::new(&CRC_32_ISCSI);

/// write all integers in a list to a [`Write`](std::io::Write) object in little endian format
#[macro_export]
macro_rules! write_le_ints{
    ($writer:expr, [$($id:expr),*]) => {
        $(
            $writer.write_all(&$id.to_le_bytes())?;
        )*
    };
}
