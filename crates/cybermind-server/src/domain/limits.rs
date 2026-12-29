//! How much people can send and keep. The size of a map is limited by
//! `cybermind-sync`.

use std::time::Duration;

pub const MB: usize = 1024 * 1024;

/// Largest message over a connection. Larger changes are uploaded.
pub const MAX_MESSAGE: usize = MB;
/// Largest request with JSON.
pub const MAX_JSON: usize = 128 * 1024;
pub const MAX_FILE: usize = 32 * MB;
/// All files of a map together.
pub const MAX_FILES: usize = 512 * MB;
pub const MAX_TOKEN: usize = 8 * 1024;

/// Bytes of a file that are read from the database at once.
pub const FILE_PIECE: usize = MB;

/// What whoever runs the server can choose, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capacity {
    /// All maps that one person has shared, with their files.
    pub storage_per_person: usize,
    /// All maps that are open at the same time. In memory each needs 6 to 25
    /// times as much, most if it has many topics with little text.
    pub open_maps: usize,
}

impl Capacity {
    /// So that even one person can open the largest map, see [`PERSON_SHARE`].
    pub const LEAST_OPEN_MAPS: usize = PERSON_SHARE * cybermind_sync::MAX_STATE;
}

impl Default for Capacity {
    fn default() -> Capacity {
        Capacity {
            storage_per_person: 2048 * MB,
            open_maps: Capacity::LEAST_OPEN_MAPS,
        }
    }
}

/// One person may open this part of [`Capacity::open_maps`], such as a fourth.
pub const PERSON_SHARE: usize = 4;
/// What the smallest open map counts, because of all that is around it.
pub const LEAST_ROOM: usize = MB / 4;

pub const MAX_MAPS_PER_PERSON: i64 = 500;
/// People and organizations with access to a map.
pub const MAX_GRANTS: usize = 500;
/// Open invitations to a map.
pub const MAX_INVITATIONS: i64 = 100;
/// Connections to a map on one server.
pub const MAX_VISITORS: usize = 200;
/// Client ids in one change. Every start of the app has its own.
pub const MAX_AUTHORS: usize = 1000;

pub const MAX_COMMENTS: i64 = 20_000;
/// Bytes of all comments of a map, because they are read together.
pub const MAX_COMMENTS_SIZE: i64 = 16 * MB as i64;
/// What each mention counts, because it is told with a name.
pub const MENTION_SIZE: i64 = 500;
/// Bytes of one comment.
pub const MAX_COMMENT: usize = 16 * 1024;
pub const MAX_MENTIONS: usize = 50;
/// Selected parts that the others see.
pub const MAX_SELECTION: usize = 50;
/// Characters of a name that others see.
pub const MAX_NAME: usize = 100;

/// Open connections of one person to one server.
pub const MAX_CONNECTIONS: usize = 20;
/// Uploads of one person to one server at the same time.
pub const MAX_UPLOADS: usize = 4;
/// The same for answers that can be large.
pub const MAX_DOWNLOADS: usize = 4;
/// Requests of one person to one server.
pub const REQUESTS: Rate = Rate {
    per_second: 20.,
    burst: 100.,
};
/// Messages of one connection.
pub const MESSAGES: Rate = Rate {
    per_second: 30.,
    burst: 60.,
};

/// Seconds that the server works on the changes of one person. Whoever needs
/// more has to wait.
pub const WORK: Rate = Rate {
    per_second: 0.5,
    burst: 10.,
};
/// Bytes and messages that wait for a slow connection before it is dropped.
pub const MAX_WAITING_SIZE: usize = 4 * MB;
pub const MAX_WAITING: usize = 512;

#[derive(Clone, Copy, Debug)]
pub struct Rate {
    pub per_second: f64,
    pub burst: f64,
}

/// How often access is checked again, and presence written down.
pub const CHECK_EVERY: Duration = Duration::from_secs(8);
/// Connections that are silent for longer are over. Together with
/// [`CHECK_EVERY`] this must stay below 30 seconds.
pub const SILENCE: Duration = Duration::from_secs(20);
/// Longest wait for an answer about access.
pub const MAX_WAIT: Duration = Duration::from_secs(5);
/// Longest time for a change of who has access, once it is its turn. Must be
/// less than the database allows a transaction to wait.
pub const MAX_ACCESS_TIME: Duration = Duration::from_secs(10);
/// Longest time that an open map waits for the database.
pub const MAX_STEP: Duration = Duration::from_secs(40);
pub const MAX_REQUEST_TIME: Duration = Duration::from_secs(30);
/// For large uploads and downloads over slow lines.
pub const MAX_TRANSFER_TIME: Duration = Duration::from_secs(600);
/// How long a map stays in memory after the last person has left.
pub const KEEP_OPEN: Duration = Duration::from_secs(30);

/// Changes after a snapshot before there is a new one.
pub const MAX_LOG_LENGTH: i64 = 1000;
/// The same in bytes, or half of the snapshot if that is more.
pub const MAX_LOG_SIZE: i64 = MB as i64;
