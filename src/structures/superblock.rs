//! a module that defines an ext4 superblock as documented on <https://docs.kernel.org/filesystems/ext4/super.html>

/// an abstraction of a superblock's data (not actually how the bits are laid out on disk)
struct Superblock {
    /// number of inodes in fs
    pub inodes_count: u32,
    /// number of blocks in fs
    pub blocks_count: u64,
    /// number of blocks that only superuser can use
    pub restricted_blocks_count: u64,
    /// number of blocks that are currently free
    pub free_blocks_count: u64,
    /// number of inodes that are currently free
    pub free_inodes_count: u32,
    /// first data block ("id of block containing the superblock structure"), is 1 if block size is 1KiB, 0 otherwise
    pub first_data_block: u32,
    /// size of block = 2^(10 + `log_block_size`)
    pub log_block_size: u32,
    // TODO: Not sure what fragments do...
    /// size of cluster = 2^(10 + `log_block_size`) (only if `bigalloc`, otherwise, is equal to `log_block_size`)
    pub log_cluster_size: i32,
    /// number of blocks in a group
    pub blocks_per_group: u32,
    /// clusters in a group, is equal to `blocks_per_group` unless `bigalloc` is enabled
    pub clusters_per_group: u32,
    /// number of inodes per group
    pub inodes_per_group: u32,
    /// time of last mount of fs in seconds.  **NOTE:** THIS VALUE MUST FIT WITHIN 40 BITS if 64-bit mode enabled (32 bits if 64-bit mode is not enabled)
    pub mount_time: u64,
    /// time of last write to fs in seconds.  **NOTE:** THIS VALUE MUST FIT WITHIN 40 BITS if 64-bit mode enabled (32 bits if 64-bit mode is not enabled)
    pub write_time: u64,
    /// number of times the fs has been mounted since last check
    pub mount_count: u16,
    /// maximum number of times the fs can be mounted before having to be checked again
    pub max_mount_count: u16,
    /// the state of the filesystem
    pub state: FsState,
    /// filesystem's error policy
    pub error_policy: ErrorPolicy,
    /// revision
    pub revision: Revision,
    /// time of last check of the fs in seconds.  **NOTE:** THIS VALUE MUST FIT WITHIN 40 BITS if 64-bit mode enabled (32 bits if 64-bit mode is not enabled)
    pub last_check_time: u64,
    /// maximum amount of time since last check before fs must be checked again
    pub check_interval: u32,

    pub creator_os: FsCreator,

    /// the default uid for reserved blocks
    pub default_reserved_uid: u16,

    // the default gid for reserved blocks
    pub default_reserved_gid: u16,
}

/// state of filesystem <https://docs.kernel.org/filesystems/ext4/super.html#super-state>
pub struct FsState {
    pub cleanly_unmounted: bool,
    pub errors_detected: bool,
    pub orphan_recovery: bool
}

/// the policy to use upon finding errors <https://docs.kernel.org/filesystems/ext4/super.html#super-state>, can be casted to [`u16`] to get the corresponding value
#[repr(u16)]
pub enum ErrorPolicy {
    Continue = 1,
    MountReadOnly = 2,
    KernelPanic = 3
}

/// the creator of the file system
#[repr(u32)]
pub enum FsCreator {
    Linux = 0,
    Hurd = 1,
    Masix = 2,
    FreeBSD = 3,
    Lites = 4
}

/// revision level <https://docs.kernel.org/filesystems/ext4/super.html#super-revision>
#[repr(u32)]
pub enum Revision {
    V1,
    V2
}
