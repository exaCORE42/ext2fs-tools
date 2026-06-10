//! a module that defines an ext4 superblock as documented on <https://docs.kernel.org/filesystems/ext4/super.html>.  <https://link.springer.com/content/pdf/10.1007/978-3-030-98467-0_2.pdf> might also be helpful

use bitflags::bitflags;

// TODO: are timestamps 40 bits even on non-64bit v2 fs?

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
    V1(VariableSizedData<u32>, CommonTimeSettings<u32>),
    V2(Features)
}

impl Revision {
    pub fn get_value(&self) -> u32 {
        match self {
            Revision::V1(_, _) => 0,
            Revision::V2(_) => 1
        }
    }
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

    pub sparse_superblock: SparseSuperblockOptions,

    // TODO: ADD SETTINGS
    /// whether filesystem has a journal
    pub journal: JournalingSettings,
    /// options with which to mount fs by default
    pub default_mount_options: DefaultMountOptions,
    /// when the fs was created in UNIX time (seconds), **NOTE:** must fit within 40 bits!
    pub fs_creation_time: u64,

    /// a set of time settings that have been extended to 40 bits for revision 2 (TODO: is this true?)
    pub common_time_settings: CommonTimeSettings<u64>,

    // NOTE: I think these are not specific to a particular feature?
    /// all nodes have >= this many bytes
    pub min_extra_inode_size: u16,
    /// new inodes should have this many bytes
    pub want_extra_inode_size: u16,

    /// some 'miscellaneous flags'
    pub flags: MiscellaneousFlags,
    /// corresponds to `s_raid_stride`.  # of blocks to write/read to/from disk before moving to another disk
    pub raid_stride: u16,
    ///
    pub raid_stripe_width: u32,

    // compatible features (features can be supported or not)

    // TODO: ADD SETTINGS
    /// allows for blocks to be allocated to directory, the parameter is the number of blocks to preallocate for directories (corresponds to `s_prealloc_dir_blocks`) (not used in linux)
    pub compat_directory_preallocation: Option<u8>,
    /// linux kernel documentation doesn't say what this does
    pub compat_imagic_inodes: Option<()>,

    // NOTE: another compat feature in journal

    /// whether the filesystem supports extended attributes
    pub compat_extended_attributes: Option<()>,

    // NOTE: additional compat feature in ro_compat_sparse_superblock

    /// has directory indices
    pub compat_directory_indices: Option<DirectoryIndexSettings>,
    /// lazy block group support
    pub compat_lazy_block_groups: Option<()>,
    /// linux documentation doesn't give additional info about this
    pub compat_exclude_inode: Option<()>,
    /// has an "exclude bitmap" (according to linux documentation)
    pub compat_exclude_bitmap: Option<()>,

    // NOTE: additional compat feature in sparse_superblock

    /// fs supports 'fast commits'
    pub compat_fast_commits: Option<()>,
    /// whether an orphan file has been allocated
    pub compat_orphan_file_allocated: Option<()>,

    // incompatible features (features MUST be supported)

    // NOTE: another incompatible feature in journal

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
    /// "multiple mount protection", protects fs from being mounted twice
    pub incompat_mmp: Option<MmpSettings>,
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
pub struct DirectoryIndexSettings {
    /// the hash seed for the HTREE (`s_hash_seed`)
    pub hash_seed: [u32; 4],
    /// the hash version
    pub hash_version: HashVersion
}

#[derive(Debug, Clone)]
pub struct MmpSettings {
    /// amount of time in seconds between MMP checking
    pub mmp_interval: u16,
    /// block number of block w/ MMP data
    pub mmp_block: u64,
}

#[derive(Debug, Clone)]
#[repr(u8)]
pub enum HashVersion {
    Legacy = 0,
    HalfMd4 = 1,
    Tea = 2,
    UnsignedLegacy = 3,
    UnsignedHalfMd4 = 4,
    UnsignedTea = 5
}

#[derive(Debug, Clone)]
pub struct MetaBlockGroupsSettings {
    /// block group number of the first block group using the meta block group scheme (i think... im not sure) <https://docs.kernel.org/filesystems/ext4/blockgroup.html>
    pub first_meta_block_group: u32
}

#[derive(Debug, Clone)]
pub enum JournalingSettings {
    /// `COMPAT_HAS_JOURNAL` is false, `INCOMPAT_JOURNAL_DEV` is false
    NoJournaling,
    /// `COMPAT_HAS_JOURNAL` is true, `INCOMPAT_JOURNAL_DEV` is false
    InternalJournaling {
        /// the journal inode number (`s_journal_inum`)
        journal_inum: u32,
        backup_settings: JournalBackupSettings
    },
    /// `COMPAT_HAS_JOURNAL` is true, `INCOMPAT_JOURNAL_DEV` is true
    ExternalJournaling {
        /// the journal superblock uuid (`s_journal_uuid`)
        journal_uuid: [u8; 16],
        /// the device number of the journal file (`s_journal_dev`)
        journal_device: u32,
        backup_settings: JournalBackupSettings
    }

    // TODO: s_jnl_backup_type
}

#[derive(Debug, Clone)]
pub struct JournalBackupSettings {
    /// if is 0 or 1 then `journal_blocks` will contain a backup of the journal's blocks.  I'm a bit confused about this setting.  It corresponds to `s_jnl_backup_type`
    pub journal_backup_type: u8,
    /// backup copy of journal blocks and size
    pub journal_blocks: [u32; 17]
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
    Mode32Bit{
        /// 32-bit standard data
        standard_data: VariableSizedData<u32>,
    },
    /// 64-bit mode
    Mode64Bit {
        /// the size of group descriptors in bytes (`s_desc_size`)
        block_descriptor_size: u16,

        /// 64-bit standard data
        standard_data: VariableSizedData<u64>,
    }
}

/// I think sparse_super2 and sparse_super are mutually exclusive (the wording on this site seems to imply that <https://man.he.net/man5/ext4>)
#[derive(Debug, Clone)]
pub enum SparseSuperblockOptions {
    None,
    /// uses sparse superblocks, i.e. only kept in groups with index = 0 or powers of 3, 5, 7
    RoCompatSparseSuper {
        /// corresponds to `COMPAT_RESIZE_INODE` (as per linux documentation, requires `RO_COMPAT_SPARSE_SUPER`).  The parameter corresponds to `s_reserved_gdt_blocks`
        compat_resize_inode: Option<u16>,
    },
    /// has support for sparse superblock v2, only storing 2 backups of the superblock
    CompatSparseSuper2 {
        /// corresponds to `COMPAT_RESIZE_INODE` (as per linux documentation, requires `RO_COMPAT_SPARSE_SUPER`).  The parameter corresponds to `s_reserved_gdt_blocks`
        compat_resize_inode: Option<u16>,

        /// block group ids of block groups that contain backup superblocks
        backup_block_groups: [u32; 2]
    }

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

#[derive(Debug, Clone)]
pub struct CommonTimeSettings<T> {
    /// time of last mount of fs in seconds.  **NOTE:** THIS VALUE MUST FIT WITHIN 40 BITS if on revision 2
    pub mount_time: T,
    /// time of last write to fs in seconds.  **NOTE:** THIS VALUE MUST FIT WITHIN 40 BITS if on revision 2
    pub write_time: T,
    /// time of last check of the fs in seconds.  **NOTE:** THIS VALUE MUST FIT WITHIN 40 BITS if on revision 2
    pub last_check_time: T,
}

bitflags! {
    /// see <https://docs.kernel.org/filesystems/ext4/super.html#super-mountopts> for documentation about each option
    #[derive(Clone, Debug, Copy)]
    pub struct DefaultMountOptions: u32 {
        const DEBUG = 0x1;
        const BSDGROUPS = 0x2;
        const XATTR_USER = 0x4;
        const ACL = 0x8;
        const UID16 = 0x10;
        const JMODE_DATA = 0x20;
        const JMODE_ORDERED = 0x40;
        const JMODE_WBACK = 0x60;
        const NOBARRIER = 0x100;
        /// enabled by default in linux 3.18 (?)
        const BLOCK_VALIDITY = 0x200;
        const DISCARD = 0x400;
        const NO_DELAYED_ALLOC = 0x800;
    }
}

bitflags! {
    /// some 'miscellaneous flags'. See <https://docs.kernel.org/filesystems/ext4/super.html#super-flags>
    #[derive(Clone, Copy, Debug)]
    pub struct MiscellaneousFlags: u32 {
        /// directory hash is signed
        const SIGNED_DIR_HASH = 0x1;
        /// directory hash in unsigned
        const UNSIGNED_DIR_HASH = 0x2;
        /// test development code
        const TEST_DEVELOPMENT = 0x4;
    }
}
