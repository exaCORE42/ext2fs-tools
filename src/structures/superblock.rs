//! a module that defines an ext4 superblock as documented on <https://docs.kernel.org/filesystems/ext4/super.html>

use bitflags::bitflags;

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
    /// revision and associated settings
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

bitflags! {
    /// state of filesystem <https://docs.kernel.org/filesystems/ext4/super.html#super-state>
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub struct FsState: u16 {
        const CleanUnmount = 0b1;
        const ErrorsDetected = 0b10;
        const OrphanRecovery = 0b100;
    }
}

/// the policy to use upon finding errors <https://docs.kernel.org/filesystems/ext4/super.html#super-state>, can be casted to [`u16`] to get the corresponding value
#[repr(u16)]
#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq)]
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

/// revision level and associated special settings <https://docs.kernel.org/filesystems/ext4/super.html#super-revision>
pub enum Revision {
    V1,
    V2(RevisionV2SuperblockFields)
}

impl Revision {
    pub fn get_value(&self) -> u32 {
        match self {
            Revision::V1 => 0,
            Revision::V2(_) => 1
        }
    }
}

#[derive(Debug, Clone)]
pub struct RevisionV2SuperblockFields {
    /// index of first non-reserved inode
    pub first_nonreserved_inode: u32,
    /// size of inode (bytes)
    pub inode_size: u16,
    /// the block group number that contains this superblock
    pub current_block_group_number: u16,
    /// features that this fs supports (or doesn't have to).  See documentation for `s_feature_compat` for more info
    pub compatible_features: CompatibleFeatures,
}

// TODO: THOROUGH REVIEW OF ALL THESE SETTINGS TO MAKE SURE THEY CORRESPOND TO CORRECT FEATURES

// TODO: change Option<()> when done to bool

/// features that this fs supports (or doesn't have to) and their associated settings <https://docs.kernel.org/filesystems/ext4/super.html#super-compat>
#[derive(Debug, Clone)]
pub struct CompatibleFeatures {
    // TODO: ADD SETTINGS
    /// allows for blocks to be allocated to directory
    pub directory_preallocation: Option<()>,
    /// linux kernel documentation doesn't say what this does
    pub imagic_inodes: Option<()>,
    // TODO: ADD SETTINGS
    /// whether filesystem has a journal
    pub journal: Option<()>,
    /// whether the filesystem supports extended attributes
    pub extended_attributes: Option<()>,
    /// corresponds to `COMPAT_RESIZE_INODE` (as per linux documentation, requires `RO_COMPAT_SPARSE_SUPER`)
    pub resize_inode: Option<()>,
    /// has directory indices
    pub directory_indices: Option<()>,
    /// lazy block group support
    pub lazy_block_groups: Option<()>,
    /// linux documentation doesn't give additional info about this
    pub exclude_inode: Option<()>,
    /// has an "exclude bitmap" (according to linux documentation)
    pub exclude_bitmap: Option<()>,
    /// has support for sparse superblock v2.  The field contains an array of the block group ids of 2 backup superblocks (the field corresponds to `s_backup_bgs`)
    pub sparse_superblock2: Option<[u32; 2]>,
    /// fs supports 'fast commits'
    pub fast_commits: Option<()>,
    /// whether an orphan file has been allocated
    pub orphan_file_allocated: Option<()>
}

impl CompatibleFeatures {
    pub fn get_value(&self) -> u32 {
        todo!()
    }
}

/// bitmask of features that must be supported and associated settings <https://docs.kernel.org/filesystems/ext4/super.html#super-incompat>
#[derive(Debug, Clone)]
pub struct IncompatibleFeatures {
    /// compression is used
    pub compression: Option<()>,
    /// directory entry stores file type
    pub filetype: Option<()>,
    /// corresponds to `INCOMPAT_RECOVER`, not sure what it does
    pub recover: Option<()>,
    /// external device used for journal
    pub journal_device: Option<()>,

}

#[derive(Debug, Clone)]
pub struct ReadOnlyIncompatibleFeatures {
    /// uses sparse superblocks, i.e. only kept in groups with index = 0 or powers of 3, 5, 7
    pub sparse_superblock: Option<()>,

}
