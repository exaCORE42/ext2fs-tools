//! a module that defines an ext4 superblock as documented on <https://docs.kernel.org/filesystems/ext4/super.html>.  <https://link.springer.com/content/pdf/10.1007/978-3-030-98467-0_2.pdf> might also be helpful

use bitflags::bitflags;

use crate::{CRC32C, write_le_ints};

use std::io::Write;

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
    KernelPanic = 3,
}

/// the creator of the file system
#[derive(Debug, Clone)]
#[repr(u32)]
pub enum FsCreator {
    Linux = 0,
    Hurd = 1,
    Masix = 2,
    FreeBSD = 3,
    Lites = 4,
}

/// revision level and associated special settings <https://docs.kernel.org/filesystems/ext4/super.html#super-revision>
pub enum Revision {
    V1(BlocksCountSettings<u32>, CommonTimeSettings<u32>),
    V2(Box<Features>),
}

impl Revision {
    pub fn get_value(&self) -> u32 {
        match self {
            Revision::V1(_, _) => 0,
            Revision::V2(_) => 1,
        }
    }
}

// TODO: THOROUGH REVIEW OF ALL THESE SETTINGS TO MAKE SURE THEY CORRESPOND TO CORRECT FEATURES

/// features that this fs supports and their associated settings <https://docs.kernel.org/filesystems/ext4/super.html#super-compat>
#[derive(Debug, Clone)]
pub struct Features {
    // TODO: what is s_overhead_blocks
    // miscellaneous settings
    /// the index of the first usable inode (non-reserved)
    pub first_inode: u32,
    /// size of inodes in bytes (total size!!)
    pub inode_size: u16,
    /// the index of the block group that holds this superblock
    pub block_group_number: u16,
    /// uuid for the volume
    pub volume_uuid: [u8; 16],
    /// label for the volume
    pub volume_name: [u8; 16],
    /// where the fs was last mounted
    pub last_mounted: [u8; 64],
    /// number of blocks to preallocate for new files (not used in linux)
    pub file_preallocation: u8,

    pub sparse_superblock: SparseSuperblockOptions,

    // TODO: ADD SETTINGS
    /// whether filesystem has a journal
    pub journal: JournalingSettings,
    /// options with which to mount fs by default
    pub default_mount_options: DefaultMountOptions,
    /// string of mount options
    pub mount_options: [u8; 64],
    /// when the fs was created in UNIX time (seconds), **NOTE:** must fit within 40 bits!
    pub fs_creation_time: u64,

    /// a set of time settings that have been extended to 40 bits for revision 2 (TODO: is this true?)
    pub common_time_settings: CommonTimeSettings<u64>,

    /// some 'miscellaneous flags'
    pub flags: MiscellaneousFlags,
    /// corresponds to `s_raid_stride`.  # of blocks to write/read to/from disk before moving to another disk
    pub raid_stride: u16,
    /// raid stripe width
    pub raid_stripe_width: u32,
    /// inode number of the lost+found directory
    pub lost_and_found_inode: u32,

    // TODO: investigate what values the encoding settings can have
    /// characterset encoding for file names
    pub encoding: u16,
    /// flags for filename character set encoding
    pub encoding_flags: u16,

    // compatible features (features can be supported or not)

    // TODO: ADD SETTINGS
    /// allows for blocks to be allocated to directory, the parameter is the number of blocks to preallocate for directories (corresponds to `s_prealloc_dir_blocks`) (not used in linux)
    pub compat_directory_preallocation: Option<u8>,
    /// linux kernel documentation doesn't say what this does
    pub compat_imagic_inodes: bool,

    // NOTE: another compat feature in journal
    /// whether the filesystem supports extended attributes
    pub compat_extended_attributes: Option<ExtendedAttributeSettings>,

    // NOTE: additional compat feature in ro_compat_sparse_superblock
    /// has directory indices
    pub compat_directory_indices: Option<DirectoryIndexSettings>,
    /// lazy block group support
    pub compat_lazy_block_groups: bool,
    /// linux documentation doesn't give additional info about this
    pub compat_exclude_inode: bool,
    /// has an "exclude bitmap" (according to linux documentation)
    pub compat_exclude_bitmap: bool,

    // NOTE: additional compat feature in sparse_superblock
    /// fs supports 'fast commits'
    pub compat_fast_commits: bool,
    /// whether an orphan file has been allocated
    pub compat_orphan_file_allocated: OrphanSettings,

    // incompatible features (features MUST be supported)

    // NOTE: another incompatible feature in journal
    /// compression is used.  The parameter corresponds to `s_algorithm_usage_bitmap` <https://www.nongnu.org/ext2-doc/ext2.html#s-algo-bitmap>, which is a bitmap of compression algorithms used (this field is unused in e2fsprogs and linux)
    pub incompat_compression: Option<CompressionAlgorithms>,
    /// directory entry stores file type
    pub incompat_filetype: bool,
    /// corresponds to `INCOMPAT_RECOVER`, not sure what it does
    pub incompat_recover: bool,
    /// fs uses meta block groups
    pub incompat_meta_block_groups: bool,
    /// fs uses extents
    pub incompat_extents: bool,
    /// 64-bit mode
    pub incompat_64bit: Feature64BitSettings,
    /// flexible block groups.  groups multiple block groups's metadata together for faster loading <https://docs.kernel.org/filesystems/ext4/blockgroup.html>.  The parameter is `s_log_groups_per_flex` which is a number s.t. num groups in flex group = s^`s_log_groups_per_flex`
    pub incompat_flex_bg: Option<u8>,
    /// corresponds to `INCOMPAT_DIRDATA`, not quite sure what it does
    pub incompat_dirdata: bool,
    /// large directory support
    pub incompat_large_dir: bool,
    /// small amounts of file data can be stored in inodes <https://docs.kernel.org/filesystems/ext4/inlinedata.html>
    pub incompat_inline_data: bool,
    /// inodes can be encrypted, corresponds to `INCOMPAT_ENCRYPT`
    pub incompat_encrypt: Option<EncryptionSettings>,
    /// directories can be case sensitive
    pub incompat_casefold: bool,

    // read only compatible features
    /// fs has stored file >= 2GB
    pub ro_compat_large_file: bool,
    /// no documentation present in the Linux docs
    pub ro_compat_btree_dir: bool,
    /// fs has file w/ size in terms of blocks
    pub ro_compat_huge_file: bool,
    /// ext3 limit on subdir limit is NOT valid
    pub ro_compat_dir_nlink: bool,
    /// fs has large inodes <https://www.spinics.net/lists/linux-ext4/msg00150.html>
    pub ro_compat_large_inodes: Option<LargeInodeSettings>,
    /// fs supports quotas? (linux docs dont specify)
    pub ro_compat_quota: Option<QuotaSettings>,
    /// fs supports bigalloc <https://docs.kernel.org/filesystems/ext4/bigalloc.html>, extents tracked in clusters, not blocks
    pub ro_compat_bigalloc: Option<BigAllocSettings>,
    /// metadata checksumming features
    pub ro_compat_metadata_checksumming: MetadataChecksummingFeatures,
    /// 'fs supports replicas' (not supported by Linux)
    pub ro_compat_replica: bool,
    /// fs is read-only
    pub ro_compat_readonly: bool,
    /// corresponds to `RO_COMPAT_PROJECT`, not sure what it does.  the parameter corresponds to `s_prj_quota_inum`, which is the "inode that tracks project quotas"
    pub ro_compat_project: Option<u32>,
    /// fs might have verity inodes <https://www.kernel.org/doc/html/latest/filesystems/ext4/verity.html>
    pub ro_compat_verity: bool,
    /// orphans may exist <https://docs.kernel.org/filesystems/ext4/orphan.html>
    pub ro_compat_orphan_present: bool,
}

impl Features {
    pub fn get_value(&self) -> u32 {
        todo!()
    }
}

#[derive(Debug, Clone)]
pub struct ExtendedAttributeSettings {
    /// inodes can store extended attribute info
    pub incompat_extended_attributes_inode: bool,
}

#[derive(Debug, Clone)]
pub struct LargeInodeSettings {
    /// all nodes have >= this many bytes
    pub min_extra_inode_size: u16,
    /// new inodes should have this many bytes
    pub want_extra_inode_size: u16,
}

#[derive(Debug, Clone)]
pub enum OrphanSettings {
    /// an orphan file has not been allocated
    NoOrphanFile {
        /// inode number of last orphan inode
        last_orphan_inode: u32,
    },
    /// an orphan file has been allocated
    OrphanFile {
        /// corresponds to `s_orphan_file_inum`, the inode number of the orphan file
        orphan_file_inode: u32,
    },
}

#[derive(Debug, Clone)]
pub struct QuotaSettings {
    /// inode number for user quota file
    pub user_quota_inode: u32,
    /// inode number for group quota file
    pub group_quota_inode: u32,
}

/// Snapshot settings.  is generic over u32 and u64 depending on mode
#[derive(Debug, Clone)]
pub struct SnapshotSettings<T> {
    /// the inode # of the "active snapshot"
    pub snapshot_inode_number: u32,
    /// id of the snapshot
    pub snapshot_id: u32,
    /// number of blocks reserved for snapshot's use
    pub reserved_blocks_count: T,
    /// inode number of snapshot list
    pub snapshot_list_inode: u32,
}

#[derive(Debug, Clone)]
pub struct EncryptionSettings {
    /// "versioning level for encryption", not sure what this does...
    pub encryption_level: u8,
    /// the algorithms used for encryption.  WHY IS THIS NOT JUST A BITFLAG?!
    pub encryption_algorithms: [EncryptionAlgorithms; 4],
    /// salt
    pub salt: [u8; 16],
}

#[derive(Debug, Clone)]
pub struct DirectoryIndexSettings {
    /// the hash seed for the HTREE (`s_hash_seed`)
    pub hash_seed: [u32; 4],
    /// the hash version
    pub hash_version: HashVersion,
}

/// multi mount protection settings that is generic for u32, u64 depending on mode
#[derive(Debug, Clone)]
pub struct MmpSettings<T> {
    /// amount of time in seconds between MMP checking
    pub mmp_interval: u16,
    /// block number of block w/ MMP data
    pub mmp_block: T,
}

#[derive(Debug, Clone)]
#[repr(u8)]
pub enum HashVersion {
    Legacy = 0,
    HalfMd4 = 1,
    Tea = 2,
    UnsignedLegacy = 3,
    UnsignedHalfMd4 = 4,
    UnsignedTea = 5,
}

#[derive(Debug, Clone)]
pub struct MetaBlockGroupsSettings {
    /// block group number of the first block group using the meta block group scheme (i think... im not sure) <https://docs.kernel.org/filesystems/ext4/blockgroup.html>
    pub first_meta_block_group: u32,
}

#[derive(Debug, Clone)]
pub enum JournalingSettings {
    /// `COMPAT_HAS_JOURNAL` is false, `INCOMPAT_JOURNAL_DEV` is false
    None,
    /// `COMPAT_HAS_JOURNAL` is true, `INCOMPAT_JOURNAL_DEV` is false
    Internal {
        /// the journal inode number (`s_journal_inum`)
        journal_inum: u32,
        backup_settings: JournalBackupSettings,
    },
    /// `COMPAT_HAS_JOURNAL` is true, `INCOMPAT_JOURNAL_DEV` is true
    External {
        /// the journal superblock uuid (`s_journal_uuid`)
        journal_uuid: [u8; 16],
        /// the device number of the journal file (`s_journal_dev`)
        journal_device: u32,
        backup_settings: JournalBackupSettings,
    }, // TODO: s_jnl_backup_type
}

#[derive(Debug, Clone)]
pub struct JournalBackupSettings {
    /// if is 0 or 1 then `journal_blocks` will contain a backup of the journal's blocks.  I'm a bit confused about this setting.  It corresponds to `s_jnl_backup_type`
    pub journal_backup_type: u8,
    /// backup copy of journal blocks and size
    pub journal_blocks: [u32; 17],
}

#[derive(Debug, Clone)]
pub struct BigAllocSettings {
    /// size of cluster = 2^(10 + `log_block_size`) (only if `bigalloc`, otherwise, is equal to `log_block_size`)
    pub log_cluster_size: u32,
    /// clusters in a group, is equal to `blocks_per_group` unless `bigalloc` is enabled
    pub clusters_per_group: u32,
}

#[derive(Debug, Clone)]
/// Error settings.  is generic over u32 and u64 depending on mode
pub struct ErrorSettings<T> {
    /// "number of errors seen", what does that mean?
    pub error_count: u32,
    /// time of last error of fs in seconds.  **NOTE:** THIS VALUE MUST FIT WITHIN 40 BITS
    pub first_error_time: u64,
    /// number of the inode that caused first error
    pub first_error_inode: u32,
    /// block that caused first error
    pub first_error_block: T,
    /// function where first error happened
    pub first_error_function: [u8; 32],
    /// line number where first error happened
    pub first_error_line: u32,
    /// error code of the first error
    pub first_error_errcode: u8,
    /// time of last error of fs in seconds.  **NOTE:** THIS VALUE MUST FIT WITHIN 40 BITS
    pub last_error_time: u64,
    /// number of the inode that caused last error
    pub last_error_inode: u32,
    /// block that caused last error
    pub last_error_block: T,
    /// function where last error happened
    pub last_error_function: [u8; 32],
    /// line number where last error happened
    pub last_error_line: u32,
    /// error code of the last error
    pub last_error_errcode: u8,
}

#[derive(Debug, Clone)]
pub enum Feature64BitSettings {
    Mode32Bit {
        /// 32-bit standard data
        standard_data: BlocksCountSettings<u32>,
        /// "multiple mount protection", protects fs from being mounted twice
        incompat_mmp: Option<MmpSettings<u32>>,

        /// fs has a snapshot (not used in linux)
        ro_compat_has_snapshot: Option<SnapshotSettings<u32>>,

        error_settings: ErrorSettings<u32>,

        /// amount of KiB written to fs total
        kbytes_written: u32,
    },
    /// 64-bit mode
    Mode64Bit {
        /// the size of group descriptors in bytes (`s_desc_size`)
        block_descriptor_size: u16,

        /// 64-bit standard data
        standard_data: BlocksCountSettings<u64>,

        /// "multiple mount protection", protects fs from being mounted twice
        incompat_mmp: Option<MmpSettings<u64>>,

        /// fs has a snapshot (not used in linux)
        ro_compat_has_snapshot: Option<SnapshotSettings<u64>>,

        error_settings: ErrorSettings<u64>,

        /// amount of KiB written to fs total
        kbytes_written: u64,
    },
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
        backup_block_groups: [u32; 2],
    },
}

#[derive(Debug, Clone)]
pub enum MetadataChecksummingFeatures {
    None,
    /// group descriptors have checksums
    GdtCsum,
    /// fs supports metadata checksums (implies GDT_CSUM), `RO_COMPAT_GDT_CSUM` must **NOT** be set
    MetadataCsum {
        /// metadata checksum seed stored in superblock.  The parameter is the checksum seed, Linux docs say that it equals `crc32c(~0, original_fs_uuid)`
        incompat_csum_seed: Option<u32>,
    },
}

/// settings that can be either 64 or 32 bit in the superblock depending on the mode
#[derive(Debug, Clone)]
pub struct BlocksCountSettings<T> {
    /// number of blocks in fs
    pub blocks_count: T,
    /// number of blocks that only superuser can use
    pub restricted_blocks_count: T,
    /// number of blocks that are currently free
    pub free_blocks_count: T,
}

#[derive(Debug, Clone)]
pub struct CommonTimeSettings<T> {
    /// time of last mount of fs in seconds.  **NOTE:** THIS VALUE MUST FIT WITHIN 40 BITS
    pub mount_time: T,
    /// time of last write to fs in seconds.  **NOTE:** THIS VALUE MUST FIT WITHIN 40 BITS
    pub write_time: T,
    /// time of last check of the fs in seconds.  **NOTE:** THIS VALUE MUST FIT WITHIN 40 BITS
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

/// encryption algorithm options <https://docs.kernel.org/filesystems/ext4/super.html#super-encrypt>
#[derive(Debug, Clone)]
#[repr(u8)]
pub enum EncryptionAlgorithms {
    Invalid = 0,
    Aes256Xts = 1,
    Aes256Gcm = 2,
    Aes256Cbc = 3,
}

bitflags! {
    /// Compression algorithms that can be used <https://www.nongnu.org/ext2-doc/ext2.html#s-algo-bitmap>
    #[derive(Debug, Clone, Copy)]
    pub struct CompressionAlgorithms: u32 {
        const LZV1 = 0x1;
        const LZRW3A = 0x2;
        const GZIP = 0x4;
        const BZIP2 = 0x8;
        const LZO = 0x10;
    }
}

// structs and methods that correspond to how the superblock data is laid out on disk

/// a struct that represents the data of the Superblock as it is laid out on disk <https://docs.kernel.org/filesystems/ext4/super.html>
#[derive(Debug, Clone)]
struct SuperblockData {
    pub inodes_count: u32,
    pub blocks_count_lo: u32,
    pub r_blocks_count_lo: u32,
    pub free_blocks_count_lo: u32,
    pub free_inodes_count: u32,
    pub first_data_block: u32,
    pub log_block_size: u32,
    pub log_cluster_size: u32,
    pub blocks_per_group: u32,
    pub clusters_per_group: u32,
    pub inodes_per_group: u32,
    pub mtime: u32,
    pub wtime: u32,
    pub mnt_count: u16,
    pub max_mnt_count: u16,
    /// magic number, should always be 0xef53
    pub magic: u16,
    pub state: u16,
    pub errors: u16,
    pub minor_rev_level: u16,
    pub lastcheck: u32,
    pub checkinterval: u32,
    pub creator_os: u32,
    pub rev_level: u32,
    pub def_resuid: u16,
    pub def_resgid: u16,
    pub first_ino: u32,
    pub inode_size: u16,
    pub block_group_nr: u16,
    pub feature_compat: u32,
    pub feature_incompat: u32,
    pub feature_ro_compat: u32,
    pub uuid: [u8; 16],
    pub volume_name: [u8; 16],
    pub last_mounted: [u8; 64],
    pub algorithm_usage_bitmap: u32,
    pub prealloc_blocks: u8,
    pub prealloc_dir_blocks: u8,
    pub reserved_gdt_blocks: u16,
    pub journal_uuid: [u8; 16],
    pub journal_inum: u32,
    pub journal_dev: u32,
    pub last_orphan: u32,
    pub hash_seed: [u32; 4],
    pub def_hash_version: u8,
    pub jnl_backup_type: u8,
    pub desc_size: u16,
    pub default_mount_opts: u32,
    pub first_meta_bg: u32,
    pub mkfs_time: u32,
    pub jnl_blocks: [u32; 17],
    pub blocks_count_hi: u32,
    pub r_blocks_count_hi: u32,
    pub free_blocks_count_hi: u32,
    pub min_extra_isize: u16,
    pub want_extra_isize: u16,
    pub flags: u32,
    pub raid_stride: u16,
    pub mmp_interval: u16,
    pub mmp_block: u64,
    pub raid_stripe_width: u32,
    pub log_groups_per_flex: u8,
    pub checksum_type: u8,
    pub encryption_level: u8,
    /// padding
    pub reserved_pad: u8,
    pub kbytes_written: u64,
    pub snapshot_inum: u32,
    pub snapshot_id: u32,
    pub snapshot_r_blocks_count: u64,
    pub snapshot_list: u32,
    pub error_count: u32,
    pub first_error_time: u32,
    pub first_error_ino: u32,
    pub first_error_block: u64,
    pub first_error_func: [u8; 32],
    pub first_error_line: u32,
    pub last_error_time: u32,
    pub last_error_ino: u32,
    pub last_error_line: u32,
    pub last_error_block: u64,
    pub last_error_func: [u8; 32],
    pub mount_opts: [u8; 64],
    pub usr_quota_inum: u32,
    pub grp_quota_inum: u32,
    pub overhead_blocks: u32,
    pub backup_bgs: [u32; 2],
    pub encrypt_algos: [u8; 4],
    pub encrypt_pw_salt: [u8; 16],
    pub lpf_ino: u32,
    pub prj_quota_inum: u32,
    pub checksum_seed: u32,
    pub wtime_hi: u8,
    pub mtime_hi: u8,
    pub mkfs_time_hi: u8,
    pub lastcheck_hi: u8,
    pub first_error_time_hi: u8,
    pub last_error_time_hi: u8,
    pub first_error_errcode: u8,
    pub last_error_errcode: u8,
    pub encoding: u16,
    pub encoding_flags: u16,
    pub orphan_file_inum: u32,
    /// padding
    pub reserved: [u32; 94],
    pub checksum: u32,
}

impl Default for SuperblockData {
    fn default() -> Self {
        Self {
            inodes_count: Default::default(),
            blocks_count_lo: Default::default(),
            r_blocks_count_lo: Default::default(),
            free_blocks_count_lo: Default::default(),
            free_inodes_count: Default::default(),
            first_data_block: Default::default(),
            log_block_size: Default::default(),
            log_cluster_size: Default::default(),
            blocks_per_group: Default::default(),
            inodes_per_group: Default::default(),
            mtime: Default::default(),
            wtime: Default::default(),
            mnt_count: Default::default(),
            max_mnt_count: Default::default(),
            magic: Default::default(),
            state: Default::default(),
            errors: Default::default(),
            minor_rev_level: Default::default(),
            lastcheck: Default::default(),
            checkinterval: Default::default(),
            creator_os: Default::default(),
            rev_level: Default::default(),
            def_resuid: Default::default(),
            def_resgid: Default::default(),
            first_ino: Default::default(),
            inode_size: Default::default(),
            block_group_nr: Default::default(),
            feature_compat: Default::default(),
            feature_incompat: Default::default(),
            feature_ro_compat: Default::default(),
            uuid: Default::default(),
            volume_name: Default::default(),
            last_mounted: [0; 64],
            algorithm_usage_bitmap: Default::default(),
            prealloc_blocks: Default::default(),
            prealloc_dir_blocks: Default::default(),
            reserved_gdt_blocks: Default::default(),
            journal_uuid: Default::default(),
            journal_inum: Default::default(),
            journal_dev: Default::default(),
            last_orphan: Default::default(),
            hash_seed: Default::default(),
            def_hash_version: Default::default(),
            jnl_backup_type: Default::default(),
            desc_size: Default::default(),
            default_mount_opts: Default::default(),
            first_meta_bg: Default::default(),
            mkfs_time: Default::default(),
            jnl_blocks: Default::default(),
            blocks_count_hi: Default::default(),
            r_blocks_count_hi: Default::default(),
            free_blocks_count_hi: Default::default(),
            min_extra_isize: Default::default(),
            want_extra_isize: Default::default(),
            flags: Default::default(),
            raid_stride: Default::default(),
            mmp_interval: Default::default(),
            mmp_block: Default::default(),
            raid_stripe_width: Default::default(),
            log_groups_per_flex: Default::default(),
            // only valid value is 1 according to Linux docs
            checksum_type: 1,
            encryption_level: Default::default(),
            reserved_pad: Default::default(),
            kbytes_written: Default::default(),
            snapshot_inum: Default::default(),
            snapshot_id: Default::default(),
            snapshot_r_blocks_count: Default::default(),
            snapshot_list: Default::default(),
            error_count: Default::default(),
            first_error_time: Default::default(),
            first_error_ino: Default::default(),
            first_error_block: Default::default(),
            first_error_func: Default::default(),
            first_error_line: Default::default(),
            last_error_time: Default::default(),
            last_error_ino: Default::default(),
            last_error_line: Default::default(),
            last_error_block: Default::default(),
            last_error_func: Default::default(),
            mount_opts: [0; 64],
            usr_quota_inum: Default::default(),
            grp_quota_inum: Default::default(),
            overhead_blocks: Default::default(),
            backup_bgs: Default::default(),
            encrypt_algos: Default::default(),
            encrypt_pw_salt: Default::default(),
            lpf_ino: Default::default(),
            prj_quota_inum: Default::default(),
            checksum_seed: Default::default(),
            wtime_hi: Default::default(),
            mtime_hi: Default::default(),
            mkfs_time_hi: Default::default(),
            lastcheck_hi: Default::default(),
            first_error_time_hi: Default::default(),
            last_error_time_hi: Default::default(),
            first_error_errcode: Default::default(),
            last_error_errcode: Default::default(),
            encoding: Default::default(),
            encoding_flags: Default::default(),
            orphan_file_inum: Default::default(),
            reserved: [0; 94],
            checksum: Default::default(),
            clusters_per_group: Default::default(),
        }
    }
}

impl SuperblockData {
    pub fn from_superblock(superblock: &Superblock) -> Self {
        let mut out = SuperblockData {
            // fields that don't vary based on features
            inodes_count: superblock.inodes_count,
            free_inodes_count: superblock.free_inodes_count,
            first_data_block: superblock.first_data_block,
            log_block_size: superblock.log_block_size,
            blocks_per_group: superblock.blocks_per_group,
            inodes_per_group: superblock.inodes_per_group,
            mnt_count: superblock.mount_count,
            max_mnt_count: superblock.max_mount_count,
            state: superblock.state.bits(),
            errors: superblock.error_policy as u16,
            rev_level: superblock.revision.get_value(),
            // minor revision level is always 0
            minor_rev_level: 0u16,
            checkinterval: superblock.check_interval,
            creator_os: superblock.creator_os.clone() as u32,
            def_resuid: superblock.default_reserved_uid,
            def_resgid: superblock.default_reserved_gid,
            magic: 0xef53,
            ..SuperblockData::default()
        };

        match &superblock.revision {
            Revision::V1(blocks_count_settings, common_time_settings) => {
                // set blocks counts
                out.blocks_count_lo = blocks_count_settings.blocks_count;
                out.r_blocks_count_lo = blocks_count_settings.restricted_blocks_count;
                out.free_blocks_count_lo = blocks_count_settings.free_blocks_count;

                // set time fields
                out.mtime = common_time_settings.mount_time;
                out.wtime = common_time_settings.write_time;
                out.lastcheck = common_time_settings.last_check_time;
            }
            Revision::V2(features) => {
                let Features {
                    first_inode,
                    inode_size,
                    block_group_number,
                    volume_uuid,
                    volume_name,
                    last_mounted,
                    file_preallocation,
                    sparse_superblock,
                    journal,
                    default_mount_options,
                    mount_options,
                    fs_creation_time,
                    common_time_settings,
                    flags,
                    raid_stride,
                    raid_stripe_width,
                    lost_and_found_inode,
                    encoding,
                    encoding_flags,
                    compat_directory_preallocation,
                    compat_imagic_inodes,
                    compat_extended_attributes,
                    compat_directory_indices,
                    compat_lazy_block_groups,
                    compat_exclude_inode,
                    compat_exclude_bitmap,
                    compat_fast_commits,
                    compat_orphan_file_allocated,
                    incompat_compression,
                    incompat_filetype,
                    incompat_recover,
                    incompat_meta_block_groups,
                    incompat_extents,
                    incompat_64bit,
                    incompat_flex_bg,
                    incompat_dirdata,
                    incompat_large_dir,
                    incompat_inline_data,
                    incompat_encrypt,
                    incompat_casefold,
                    ro_compat_large_file,
                    ro_compat_btree_dir,
                    ro_compat_huge_file,
                    ro_compat_dir_nlink,
                    ro_compat_large_inodes,
                    ro_compat_quota,
                    ro_compat_bigalloc,
                    ro_compat_metadata_checksumming,
                    ro_compat_replica,
                    ro_compat_readonly,
                    ro_compat_project,
                    ro_compat_verity,
                    ro_compat_orphan_present,
                } = &**features;
                out.first_ino = *first_inode;
                out.inode_size = *inode_size;
                out.block_group_nr = *block_group_number;
                out.uuid = *volume_uuid;
                out.volume_name = *volume_name;
                out.last_mounted = *last_mounted;
                out.prealloc_blocks = *file_preallocation;
                out.mount_opts = *mount_options;
                out.default_mount_opts = default_mount_options.bits();
                out.flags = flags.bits();
                out.raid_stride = *raid_stride;
                out.raid_stripe_width = *raid_stripe_width;
                out.lpf_ino = *lost_and_found_inode;
                out.encoding = *encoding;
                out.encoding_flags = *encoding_flags;

                // time data
                out.mtime = common_time_settings.mount_time as u32;
                out.mtime_hi = (common_time_settings.mount_time >> 32) as u8;
                out.wtime = common_time_settings.write_time as u32;
                out.wtime_hi = (common_time_settings.write_time >> 32) as u8;
                out.lastcheck = common_time_settings.last_check_time as u32;
                out.lastcheck_hi = (common_time_settings.last_check_time >> 32) as u8;
                out.mkfs_time = *fs_creation_time as u32;
                out.mkfs_time_hi = (*fs_creation_time >> 32) as u8;

                // features
                let mut compat_features = CompatibleFeatures::empty();
                let mut incompat_features = IncompatibleFeatures::empty();
                let mut ro_compat_features = ReadOnlyCompatibleFeatures::empty();

                match sparse_superblock {
                    SparseSuperblockOptions::None => (),
                    SparseSuperblockOptions::RoCompatSparseSuper {
                        compat_resize_inode,
                    } => {
                        ro_compat_features |= ReadOnlyCompatibleFeatures::RO_COMPAT_SPARSE_SUPER;
                        if let Some(reserved_gdt_blocks) = compat_resize_inode {
                            compat_features |= CompatibleFeatures::COMPAT_RESIZE_INODE;
                            out.reserved_gdt_blocks = *reserved_gdt_blocks;
                        }
                    }
                    SparseSuperblockOptions::CompatSparseSuper2 {
                        compat_resize_inode,
                        backup_block_groups,
                    } => {
                        compat_features |= CompatibleFeatures::COMPAT_SPARSE_SUPER2;
                        if let Some(reserved_gdt_blocks) = compat_resize_inode {
                            compat_features |= CompatibleFeatures::COMPAT_RESIZE_INODE;
                            out.reserved_gdt_blocks = *reserved_gdt_blocks;
                        }
                        out.backup_bgs = *backup_block_groups;
                    }
                }

                match journal {
                    JournalingSettings::None => (),
                    JournalingSettings::Internal {
                        journal_inum,
                        backup_settings,
                    } => {
                        compat_features |= CompatibleFeatures::COMPAT_HAS_JOURNAL;

                        out.journal_inum = *journal_inum;
                        // TODO: check that this is correct...
                        out.jnl_backup_type = backup_settings.journal_backup_type;
                        out.jnl_blocks = backup_settings.journal_blocks;
                    }
                    JournalingSettings::External {
                        journal_uuid,
                        journal_device,
                        backup_settings,
                    } => {
                        compat_features |= CompatibleFeatures::COMPAT_HAS_JOURNAL;
                        incompat_features |= IncompatibleFeatures::INCOMPAT_JOURNAL_DEV;

                        out.journal_uuid = *journal_uuid;
                        out.journal_dev = *journal_device;
                        out.jnl_backup_type = backup_settings.journal_backup_type;
                        out.jnl_blocks = backup_settings.journal_blocks;
                    }
                };

                if let Some(prealloc_dir_blocks) = compat_directory_preallocation {
                    compat_features |= CompatibleFeatures::COMPAT_DIR_PREALLOC;
                    out.prealloc_dir_blocks = *prealloc_dir_blocks;
                }

                if *compat_imagic_inodes {
                    compat_features |= CompatibleFeatures::COMPAT_IMAGIC_INODES;
                }

                if let Some(extended_attribute_settings) = compat_extended_attributes {
                    compat_features |= CompatibleFeatures::COMPAT_EXT_ATTR;
                    if extended_attribute_settings.incompat_extended_attributes_inode {
                        incompat_features |= IncompatibleFeatures::INCOMPAT_EA_INODE;
                    }
                }

                if let Some(index_settings) = compat_directory_indices {
                    compat_features |= CompatibleFeatures::COMPAT_DIR_INDEX;

                    out.hash_seed = index_settings.hash_seed;
                    out.def_hash_version = index_settings.hash_version.clone() as u8;
                }

                if *compat_lazy_block_groups {
                    compat_features |= CompatibleFeatures::COMPAT_LAZY_BG;
                }

                if *compat_exclude_inode {
                    compat_features |= CompatibleFeatures::COMPAT_EXCLUDE_INODE;
                }

                if *compat_exclude_bitmap {
                    compat_features |= CompatibleFeatures::COMPAT_EXCLUDE_BITMAP;
                }

                if *compat_fast_commits {
                    compat_features |= CompatibleFeatures::COMPAT_FAST_COMMIT;
                }

                match compat_orphan_file_allocated {
                    OrphanSettings::NoOrphanFile { last_orphan_inode } => {
                        out.last_orphan = *last_orphan_inode;
                    }
                    OrphanSettings::OrphanFile { orphan_file_inode } => {
                        compat_features |= CompatibleFeatures::COMPAT_ORPHAN_FILE;

                        out.orphan_file_inum = *orphan_file_inode;
                    }
                }

                if let Some(compression_algos) = incompat_compression {
                    incompat_features |= IncompatibleFeatures::INCOMPAT_COMPRESSION;

                    out.algorithm_usage_bitmap = compression_algos.bits();
                }

                if *incompat_filetype {
                    incompat_features |= IncompatibleFeatures::INCOMPAT_FILETYPE;
                }

                if *incompat_recover {
                    incompat_features |= IncompatibleFeatures::INCOMPAT_RECOVER;
                }

                if *incompat_meta_block_groups {
                    incompat_features |= IncompatibleFeatures::INCOMPAT_META_BG;
                }

                if *incompat_extents {
                    incompat_features |= IncompatibleFeatures::INCOMPAT_EXTENTS;
                }

                match incompat_64bit {
                    Feature64BitSettings::Mode32Bit {
                        standard_data,
                        incompat_mmp,
                        ro_compat_has_snapshot,
                        error_settings,
                        kbytes_written,
                    } => {
                        out.blocks_count_lo = standard_data.blocks_count;
                        out.r_blocks_count_lo = standard_data.restricted_blocks_count;
                        out.free_blocks_count_lo = standard_data.free_blocks_count;

                        if let Some(mmp_settings) = incompat_mmp {
                            incompat_features |= IncompatibleFeatures::INCOMPAT_MMP;

                            out.mmp_interval = mmp_settings.mmp_interval;
                            out.mmp_block = mmp_settings.mmp_block as u64;
                        }

                        if let Some(snapshot_settings) = ro_compat_has_snapshot {
                            ro_compat_features |= ReadOnlyCompatibleFeatures::RO_COMPAT_HAS_SNAPSHOT;

                            out.snapshot_inum = snapshot_settings.snapshot_inode_number;
                            out.snapshot_id = snapshot_settings.snapshot_id;
                            out.snapshot_r_blocks_count =
                                snapshot_settings.reserved_blocks_count as u64;
                            out.snapshot_list = snapshot_settings.snapshot_list_inode;
                        }

                        out.error_count = error_settings.error_count;
                        out.first_error_time = error_settings.first_error_time as u32;
                        out.first_error_time_hi = (error_settings.first_error_time >> 32) as u8;
                        out.first_error_ino = error_settings.first_error_inode;
                        out.first_error_block = error_settings.first_error_block as u64;
                        out.first_error_func = error_settings.first_error_function;
                        out.first_error_line = error_settings.first_error_line;
                        out.first_error_errcode = error_settings.first_error_errcode;
                        out.last_error_time = error_settings.last_error_time as u32;
                        out.last_error_time_hi = (error_settings.last_error_time >> 32) as u8;
                        out.last_error_ino = error_settings.last_error_inode;
                        out.last_error_block = error_settings.last_error_block as u64;
                        out.last_error_func = error_settings.last_error_function;
                        out.last_error_line = error_settings.last_error_line;
                        out.last_error_errcode = error_settings.last_error_errcode;

                        out.kbytes_written = *kbytes_written as u64;
                    }
                    Feature64BitSettings::Mode64Bit {
                        block_descriptor_size,
                        standard_data,
                        incompat_mmp,
                        ro_compat_has_snapshot,
                        error_settings,
                        kbytes_written,
                    } => {
                        incompat_features |= IncompatibleFeatures::INCOMPAT_64BIT;
                        out.desc_size = *block_descriptor_size;
                        (out.blocks_count_hi, out.blocks_count_lo) =
                            split_bytes(standard_data.blocks_count);
                        (out.r_blocks_count_hi, out.r_blocks_count_lo) =
                            split_bytes(standard_data.restricted_blocks_count);
                        (out.free_blocks_count_hi, out.free_blocks_count_lo) =
                            split_bytes(standard_data.free_blocks_count);

                        if let Some(mmp_settings) = incompat_mmp {
                            incompat_features |= IncompatibleFeatures::INCOMPAT_MMP;

                            out.mmp_interval = mmp_settings.mmp_interval;
                            out.mmp_block = mmp_settings.mmp_block;
                        }

                        if let Some(snapshot_settings) = ro_compat_has_snapshot {
                            ro_compat_features |= ReadOnlyCompatibleFeatures::RO_COMPAT_HAS_SNAPSHOT;

                            out.snapshot_inum = snapshot_settings.snapshot_inode_number;
                            out.snapshot_id = snapshot_settings.snapshot_id;
                            out.snapshot_r_blocks_count = snapshot_settings.reserved_blocks_count;
                            out.snapshot_list = snapshot_settings.snapshot_list_inode;
                        }

                        out.error_count = error_settings.error_count;
                        out.first_error_time = error_settings.first_error_time as u32;
                        out.first_error_time_hi = (error_settings.first_error_time >> 32) as u8;
                        out.first_error_ino = error_settings.first_error_inode;
                        out.first_error_block = error_settings.first_error_block;
                        out.first_error_func = error_settings.first_error_function;
                        out.first_error_line = error_settings.first_error_line;
                        out.first_error_errcode = error_settings.first_error_errcode;
                        out.last_error_time = error_settings.last_error_time as u32;
                        out.last_error_time_hi = (error_settings.last_error_time >> 32) as u8;
                        out.last_error_ino = error_settings.last_error_inode;
                        out.last_error_block = error_settings.last_error_block;
                        out.last_error_func = error_settings.last_error_function;
                        out.last_error_line = error_settings.last_error_line;
                        out.last_error_errcode = error_settings.last_error_errcode;

                        out.kbytes_written = *kbytes_written;
                    }
                };

                if *ro_compat_orphan_present {
                    ro_compat_features |= ReadOnlyCompatibleFeatures::RO_COMPAT_ORPHAN_PRESENT;
                }

                if *ro_compat_verity {
                    ro_compat_features |= ReadOnlyCompatibleFeatures::RO_COMPAT_VERITY;
                }

                if *ro_compat_readonly {
                    ro_compat_features |= ReadOnlyCompatibleFeatures::RO_COMPAT_READONLY;
                }

                if *ro_compat_replica {
                    ro_compat_features |= ReadOnlyCompatibleFeatures::RO_COMPAT_REPLICA;
                }

                if *incompat_dirdata {
                    incompat_features |= IncompatibleFeatures::INCOMPAT_DIRDATA;
                }

                if *incompat_large_dir {
                    incompat_features |= IncompatibleFeatures::INCOMPAT_LARGEDIR;
                }

                if *incompat_inline_data {
                    incompat_features |= IncompatibleFeatures::INCOMPAT_INLINE_DATA;
                }

                if *incompat_casefold {
                    incompat_features |= IncompatibleFeatures::INCOMPAT_CASEFOLD;
                }

                if *ro_compat_large_file {
                    ro_compat_features |= ReadOnlyCompatibleFeatures::RO_COMPAT_LARGE_FILE;
                }

                if *ro_compat_btree_dir {
                    ro_compat_features |= ReadOnlyCompatibleFeatures::RO_COMPAT_BTREE_DIR;
                }

                if *ro_compat_huge_file {
                    ro_compat_features |= ReadOnlyCompatibleFeatures::RO_COMPAT_HUGE_FILE;
                }

                if *ro_compat_dir_nlink {
                    ro_compat_features |= ReadOnlyCompatibleFeatures::RO_COMPAT_DIR_NLINK;
                }

                if let Some(large_inode_settings) = ro_compat_large_inodes {
                    ro_compat_features |= ReadOnlyCompatibleFeatures::RO_COMPAT_EXTRA_ISIZE;

                    out.min_extra_isize = large_inode_settings.min_extra_inode_size;
                    out.want_extra_isize = large_inode_settings.want_extra_inode_size;
                }

                if let Some(log_groups_per_flex) = incompat_flex_bg {
                    incompat_features |= IncompatibleFeatures::INCOMPAT_FLEX_BG;

                    out.log_groups_per_flex = *log_groups_per_flex;
                }

                if let Some(encryption_settings) = incompat_encrypt {
                    incompat_features |= IncompatibleFeatures::INCOMPAT_ENCRYPT;

                    out.encryption_level = encryption_settings.encryption_level;

                    out.encrypt_algos = encryption_settings
                        .encryption_algorithms
                        .clone()
                        .map(|v| v as u8);
                }

                if let Some(project_quota_inode) = ro_compat_project {
                    ro_compat_features |= ReadOnlyCompatibleFeatures::RO_COMPAT_PROJECT;

                    out.prj_quota_inum = *project_quota_inode;
                }

                if let Some(quota_settings) = ro_compat_quota {
                    ro_compat_features |= ReadOnlyCompatibleFeatures::RO_COMPAT_QUOTA;

                    out.usr_quota_inum = quota_settings.user_quota_inode;
                    out.grp_quota_inum = quota_settings.group_quota_inode;
                }

                if let Some(bigalloc_settings) = ro_compat_bigalloc {
                    ro_compat_features |= ReadOnlyCompatibleFeatures::RO_COMPAT_BIGALLOC;

                    out.log_cluster_size = bigalloc_settings.log_cluster_size;

                    out.clusters_per_group = bigalloc_settings.clusters_per_group;
                } else {
                    out.log_cluster_size = out.log_block_size;
                }

                match ro_compat_metadata_checksumming {
                    MetadataChecksummingFeatures::None => (),
                    MetadataChecksummingFeatures::GdtCsum => {
                        ro_compat_features |= ReadOnlyCompatibleFeatures::RO_COMPAT_GDT_CSUM;
                    }
                    MetadataChecksummingFeatures::MetadataCsum { incompat_csum_seed } => {
                        ro_compat_features |= ReadOnlyCompatibleFeatures::RO_COMPAT_METADATA_CSUM;

                        if let Some(checksum_seed) = incompat_csum_seed {
                            incompat_features |= IncompatibleFeatures::INCOMPAT_CSUM_SEED;

                            out.checksum_seed = *checksum_seed;
                        }
                    }
                }
                out.feature_compat = compat_features.bits();
                out.feature_incompat = incompat_features.bits();
                out.feature_ro_compat = ro_compat_features.bits();

                // calculate checksum
                out.checksum = out.calculate_checksum();
            }
        }

        out
    }

    /// gets an array of bytes of the superblock that does not include the checksum
    fn superblock_byte_array_no_checksum(&self) -> Result<Box<[u8; 1020]>, std::io::Error> {
        fn array_u32_write(arr: &[u32], writer: &mut impl Write) -> Result<(), std::io::Error> {
            for i in arr {
                writer.write_all(&i.to_le_bytes())?;
            }
            Ok(())
        }

        let mut buffer = Box::new([0; 1020]);
        let mut buf_mut = (*buffer).as_mut();
        write_le_ints!(
            buf_mut,
            [
                self.inodes_count,
                self.blocks_count_lo,
                self.r_blocks_count_lo,
                self.free_blocks_count_lo,
                self.free_inodes_count,
                self.first_data_block,
                self.log_block_size,
                self.log_cluster_size,
                self.blocks_per_group,
                self.clusters_per_group,
                self.inodes_per_group,
                self.mtime,
                self.wtime,
                self.mnt_count,
                self.max_mnt_count,
                self.magic,
                self.state,
                self.errors,
                self.minor_rev_level,
                self.lastcheck,
                self.checkinterval,
                self.creator_os,
                self.rev_level,
                self.def_resuid,
                self.def_resgid,
                self.first_ino,
                self.inode_size,
                self.block_group_nr,
                self.feature_compat,
                self.feature_incompat,
                self.feature_ro_compat
            ]
        );
        buf_mut.write_all(&self.uuid)?;
        buf_mut.write_all(&self.volume_name)?;
        buf_mut.write_all(&self.last_mounted)?;

        write_le_ints!(
            buf_mut,
            [
                self.algorithm_usage_bitmap,
                self.prealloc_blocks,
                self.prealloc_dir_blocks,
                self.reserved_gdt_blocks
            ]
        );
        buf_mut.write_all(&self.journal_uuid)?;

        write_le_ints!(
            buf_mut,
            [self.journal_inum, self.journal_dev, self.last_orphan]
        );
        array_u32_write(&self.hash_seed, &mut buf_mut)?;
        write_le_ints!(
            buf_mut,
            [
                self.def_hash_version,
                self.jnl_backup_type,
                self.desc_size,
                self.default_mount_opts,
                self.first_meta_bg,
                self.mkfs_time
            ]
        );
        array_u32_write(&self.jnl_blocks, &mut buf_mut)?;
        write_le_ints!(
            buf_mut,
            [
                self.blocks_count_hi,
                self.r_blocks_count_hi,
                self.free_blocks_count_hi,
                self.min_extra_isize,
                self.want_extra_isize,
                self.flags,
                self.raid_stride,
                self.mmp_interval,
                self.mmp_block,
                self.raid_stripe_width,
                self.log_groups_per_flex,
                self.checksum_type,
                self.encryption_level,
                self.reserved_pad,
                self.kbytes_written,
                self.snapshot_inum,
                self.snapshot_id,
                self.snapshot_r_blocks_count,
                self.snapshot_list,
                self.error_count,
                self.first_error_time,
                self.first_error_ino,
                self.first_error_block
            ]
        );
        buf_mut.write_all(&self.first_error_func)?;
        write_le_ints!(
            buf_mut,
            [
                self.first_error_line,
                self.last_error_time,
                self.last_error_ino,
                self.last_error_line,
                self.last_error_block
            ]
        );
        buf_mut.write_all(&self.last_error_func)?;
        buf_mut.write_all(&self.mount_opts)?;
        write_le_ints!(
            buf_mut,
            [
                self.usr_quota_inum,
                self.grp_quota_inum,
                self.overhead_blocks
            ]
        );
        array_u32_write(&self.backup_bgs, &mut buf_mut)?;
        buf_mut.write_all(&self.encrypt_algos)?;
        buf_mut.write_all(&self.encrypt_pw_salt)?;
        write_le_ints!(
            buf_mut,
            [
                self.lpf_ino,
                self.prj_quota_inum,
                self.checksum_seed,
                self.wtime_hi,
                self.mtime_hi,
                self.mkfs_time_hi,
                self.lastcheck_hi,
                self.first_error_time_hi,
                self.last_error_time_hi,
                self.first_error_errcode,
                self.last_error_errcode,
                self.encoding,
                self.encoding_flags,
                self.orphan_file_inum
            ]
        );
        array_u32_write(&self.reserved, &mut buf_mut)?;
        Ok(buffer)
    }

    /// calculcates the checksum for the superblock, panics if there is a write error
    fn calculate_checksum(&self) -> u32 {
        let serialized_data = self.superblock_byte_array_no_checksum().unwrap();
        CRC32C.checksum(&*serialized_data)
    }

    /// write the superblock's data to an object implementing the [Write] trait
    pub fn write(&self, writer: &mut impl Write) -> Result<(), std::io::Error> {
        writer.write_all(&*self.superblock_byte_array_no_checksum()?)?;
        writer.write_all(&self.checksum.to_le_bytes())?;
        Ok(())
    }
}

bitflags! {
    #[derive(Debug, Clone, Copy)]
    pub struct CompatibleFeatures: u32 {
        const COMPAT_DIR_PREALLOC = 0x1;
        const COMPAT_IMAGIC_INODES = 0x2;
        const COMPAT_HAS_JOURNAL = 0x4;
        const COMPAT_EXT_ATTR = 0x8;
        const COMPAT_RESIZE_INODE = 0x10;
        const COMPAT_DIR_INDEX = 0x20;
        const COMPAT_LAZY_BG = 0x40;
        const COMPAT_EXCLUDE_INODE = 0x80;
        const COMPAT_EXCLUDE_BITMAP = 0x100;
        const COMPAT_SPARSE_SUPER2 = 0x200;
        const COMPAT_FAST_COMMIT = 0x400;
        const COMPAT_ORPHAN_FILE = 0x1000;
    }
}

bitflags! {
    #[derive(Debug, Clone, Copy)]
    pub struct IncompatibleFeatures: u32 {
        const INCOMPAT_COMPRESSION = 0x1;
        const INCOMPAT_FILETYPE = 0x2;
        const INCOMPAT_RECOVER = 0x4;
        const INCOMPAT_JOURNAL_DEV = 0x8;
        const INCOMPAT_META_BG = 0x10;
        const INCOMPAT_EXTENTS = 0x40;
        const INCOMPAT_64BIT = 0x80;
        const INCOMPAT_MMP = 0x100;
        const INCOMPAT_FLEX_BG = 0x200;
        const INCOMPAT_EA_INODE = 0x400;
        const INCOMPAT_DIRDATA = 0x1000;
        const INCOMPAT_CSUM_SEED = 0x2000;
        const INCOMPAT_LARGEDIR = 0x4000;
        const INCOMPAT_INLINE_DATA = 0x8000;
        const INCOMPAT_ENCRYPT = 0x10_000;
        const INCOMPAT_CASEFOLD = 0x20_000;
    }
}

bitflags! {
    #[derive(Debug, Clone, Copy)]
    pub struct ReadOnlyCompatibleFeatures: u32 {
        const RO_COMPAT_SPARSE_SUPER= 0x1;
        const RO_COMPAT_LARGE_FILE=0x2;
        const RO_COMPAT_BTREE_DIR=0x4;
        const RO_COMPAT_HUGE_FILE=0x8;
        const RO_COMPAT_GDT_CSUM=0x10;
        const RO_COMPAT_DIR_NLINK=0x20;
        const RO_COMPAT_EXTRA_ISIZE=0x40;
        const RO_COMPAT_HAS_SNAPSHOT=0x80;
        const RO_COMPAT_QUOTA=0x100;
        const RO_COMPAT_BIGALLOC=0x200;
        const RO_COMPAT_METADATA_CSUM=0x400;
        const RO_COMPAT_REPLICA=0x800;
        const RO_COMPAT_READONLY=0x1000;
        const RO_COMPAT_PROJECT=0x2000;
        const RO_COMPAT_VERITY=0x8000;
        const RO_COMPAT_ORPHAN_PRESENT=0x10_000;
    }
}

/// splits a 64 bit number into a tuple of 32 bit numbers (bytes_hi, bytes_lo)
fn split_bytes(starting_int: u64) -> (u32, u32) {
    ((starting_int >> 32) as u32, starting_int as u32)
}
