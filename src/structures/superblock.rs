//! a module that defines an ext4 superblock as documented on <https://docs.kernel.org/filesystems/ext4/super.html>

use std::primitive;

use bitflags::bitflags;

/// an abstraction of a superblock's data (not actually how the bits are laid out on disk)
struct Superblock {
    /// number of inodes in fs
    pub inodes_count: u32,
    /// number of inodes that are currently free
    pub free_inodes_count: u32,
    /// first data block ("id of block containing the superblock structure"), is 1 if block size is 1KiB, 0 otherwise
    pub first_data_block: u32,
    /// size of block = 2^(10 + `log_block_size`)
    pub log_block_size: u32,

    /// number of blocks in a group
    pub blocks_per_group: u32,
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
    /// features and their corresponding settings
    pub features: Features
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
    V1(VariableSizedData<u32>),
    V2(RevisionV2SuperblockFields)
}

impl Revision {
    pub fn get_value(&self) -> u32 {
        match self {
            Revision::V1(_) => 0,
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
    pub compatible_features: Features,
}

// TODO: THOROUGH REVIEW OF ALL THESE SETTINGS TO MAKE SURE THEY CORRESPOND TO CORRECT FEATURES

// TODO: change Option<()> when done to bool

/// features that this fs supports and their associated settings <https://docs.kernel.org/filesystems/ext4/super.html#super-compat>
#[derive(Debug, Clone)]
pub struct Features {
    // miscellaneous settings

    /// the index of the first usable inode (non-reserved)
    pub first_inode: u32,
    /// size of inodes in bytes
    pub inode_size: u32,
    /// the index of the block group that holds this superblock
    pub block_group_number: u32,
    /// uuid for the volume
    pub volume_uuid: [u8; 16],
    /// label for the volume
    pub volume_name: [u8; 16],
    /// where the fs was last mounted
    pub last_mounted: [u8; 64],
    /// number of blocks to preallocate for new files (not used in linux)
    pub file_preallocation: u8,
    /// inode number of last orphan file
    pub last_orphan_inode: u32,

    // compatible features (features can be supported or not)

    // TODO: ADD SETTINGS
    /// allows for blocks to be allocated to directory, the parameter is the number of blocks to preallocate for directories (corresponds to `s_prealloc_dir_blocks`) (not used in linux)
    pub compat_directory_preallocation: Option<u8>,
    /// linux kernel documentation doesn't say what this does
    pub compat_imagic_inodes: Option<()>,
    // TODO: ADD SETTINGS
    /// whether filesystem has a journal
    pub compat_journal: JournalingSettings,
    /// whether the filesystem supports extended attributes
    pub compat_extended_attributes: Option<()>,

    // NOTE: additional compat feature in ro_compat_sparse_superblock

    /// has directory indices
    pub compat_directory_indices: Option<()>,
    /// lazy block group support
    pub compat_lazy_block_groups: Option<()>,
    /// linux documentation doesn't give additional info about this
    pub compat_exclude_inode: Option<()>,
    /// has an "exclude bitmap" (according to linux documentation)
    pub compat_exclude_bitmap: Option<()>,
    /// has support for sparse superblock v2.  The field contains an array of the block group ids of 2 backup superblocks (the field corresponds to `s_backup_bgs`)
    pub compat_sparse_superblock2: Option<[u32; 2]>,
    /// fs supports 'fast commits'
    pub compat_fast_commits: Option<()>,
    /// whether an orphan file has been allocated
    pub compat_orphan_file_allocated: Option<()>,

    // incompatible features (features MUST be supported)

    // NOTE: another incompatible feature in compat_journal

    /// compression is used
    pub incompat_compression: Option<()>,
    /// directory entry stores file type
    pub incompat_filetype: Option<()>,
    /// corresponds to `INCOMPAT_RECOVER`, not sure what it does
    pub incompat_recover: Option<()>,
    /// fs uses meta block groups
    pub incompat_meta_block_groups: Option<()>,
    /// fs uses extents
    pub incompat_extents: Option<()>,
    /// 64-bit mode
    pub incompat_64bit: Feature64BitSettings,
    /// "multiple mount protection"
    pub incompat_mmp: Option<()>,
    /// flexible block groups
    pub incompat_flex_bg: Option<()>,
    /// inodes can store extended attribute info
    pub incompat_ea_inode: Option<()>,
    /// corresponds to `INCOMPAT_DIRDATA`, not quite sure what it does
    pub incompat_dirdata: Option<()>,
    /// metadata checksum seed stored in superblock
    pub incompat_csum_seed: Option<()>,
    /// large directory support
    pub incompat_large_dir: Option<()>,
    /// small amounts of file data can be stored in inodes <https://docs.kernel.org/filesystems/ext4/inlinedata.html>
    pub incompat_inline_data: Option<()>,
    /// inodes can be encrypted, corresponds to `INCOMPAT_ENCRYPT`
    pub incompat_encrypt: Option<()>,
    /// directories can be case sensitive
    pub incompat_casefold: Option<()>,

    // read only compatible features

    /// uses sparse superblocks, i.e. only kept in groups with index = 0 or powers of 3, 5, 7
    pub ro_compat_sparse_superblock: Option<SparseSuperblockSettings>,
    /// fs has stored file >= 2GB
    pub ro_compat_large_file: Option<()>,
    /// no documentation present in the Linux docs
    pub ro_compat_btree_dir: Option<()>,
    /// fs has file w/ size in terms of blocks
    pub ro_compat_huge_file: Option<()>,
    /// ext3 limit on subdir limit is NOT valid
    pub ro_compat_dir_nlink: Option<()>,
    /// fs has large inodes
    pub ro_compat_large_inodes: Option<()>,
    /// fs has a snapshot
    pub ro_compat_has_snapshot: Option<()>,
    /// fs supports quotas? (linux docs dont specify)
    pub ro_compat_quota: Option<()>,
    /// fs supports bigalloc <https://docs.kernel.org/filesystems/ext4/bigalloc.html>, extents tracked in clusters, not blocks
    pub ro_compat_bigalloc: Option<BigAllocSettings>,
    /// metadata checksumming features
    pub ro_compat_metadata_checksumming: MetadataChecksummingFeatures,
    /// 'fs supports replicas' (not supported by Linux)
    pub ro_compat_replica: Option<()>,
    /// fs is read-only
    pub ro_compat_readonly: Option<()>,
    /// corresponds to `RO_COMPAT_PROJECT`, not sure what it does
    pub ro_compat_project: Option<()>,
    /// fs might have verity inodes <https://www.kernel.org/doc/html/latest/filesystems/ext4/verity.html>
    pub ro_compat_verity: Option<()>,
    /// orphans may exist <https://docs.kernel.org/filesystems/ext4/orphan.html>
    pub ro_compat_orphan_present: Option<()>
}

impl Features {
    pub fn get_value(&self) -> u32 {
        todo!()
    }
}

#[derive(Debug, Clone)]
pub enum JournalingSettings {
    /// `COMPAT_HAS_JOURNAL` is false, `INCOMPAT_JOURNAL_DEV` is false
    NoJournaling,
    /// `COMPAT_HAS_JOURNAL` is true, `INCOMPAT_JOURNAL_DEV` is false, the parameter is the journal inode number (`s_journal_inum`)
    InternalJournaling(u32),
    /// `COMPAT_HAS_JOURNAL` is true, `INCOMPAT_JOURNAL_DEV` is true.  The parameters are the journal superblock uuid (`s_journal_uuid`) and the device number of the journal file (`s_journal_dev`)
    ExternalJournaling([u8; 16], u32)
}

#[derive(Debug, Clone)]
pub struct BigAllocSettings {
    /// size of cluster = 2^(10 + `log_block_size`) (only if `bigalloc`, otherwise, is equal to `log_block_size`)
    pub log_cluster_size: i32,
    /// clusters in a group, is equal to `blocks_per_group` unless `bigalloc` is enabled
    pub clusters_per_group: u32,
}

#[derive(Debug, Clone)]
pub enum Feature64BitSettings {
    Mode32Bit(VariableSizedData<u32>),
    Mode64Bit(VariableSizedData<u64>)
}

#[derive(Debug, Clone)]
pub struct SparseSuperblockSettings {
    /// corresponds to `COMPAT_RESIZE_INODE` (as per linux documentation, requires `RO_COMPAT_SPARSE_SUPER`).  The parameter corresponds to `s_reserved_gdt_blocks`
    pub compat_resize_inode: Option<u16>,
}

#[derive(Debug, Clone)]
pub enum MetadataChecksummingFeatures {
    None,
    /// group descriptors have checksums
    GdtCsum(Option<()>),
    /// fs supports metadata checksums, `RO_COMPAT_GDT_CSUM` must **NOT** be set
    MetadataCsum(Option<()>)
}

/// settings that can be either 64 or 32 bit in the superblock depending on the mode
#[derive(Debug, Clone)]
pub struct VariableSizedData<T> {
    /// number of blocks in fs
    pub blocks_count: T,
    /// number of blocks that only superuser can use
    pub restricted_blocks_count: T,
    /// number of blocks that are currently free
    pub free_blocks_count: T,
}
