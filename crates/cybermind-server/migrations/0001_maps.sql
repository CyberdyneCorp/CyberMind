-- Maps with their changes. Everything about a map goes when its row goes.
CREATE TABLE maps (
    id uuid PRIMARY KEY,
    created_by text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    -- The number of the last change.
    number bigint NOT NULL DEFAULT 0,
    -- All changes up to this number in one.
    snapshot bytea NOT NULL,
    snapshot_number bigint NOT NULL DEFAULT 0,
    -- Bytes of the changes after the snapshot.
    log_size bigint NOT NULL DEFAULT 0,
    -- Bytes of all files.
    files_size bigint NOT NULL DEFAULT 0,
    -- Whether it has an owner. If that failed, it is deleted after a while.
    is_ready boolean NOT NULL DEFAULT false
);
CREATE INDEX maps_created_by ON maps (created_by);
CREATE INDEX maps_not_ready ON maps (created_at) WHERE NOT is_ready;

CREATE TABLE changes (
    map_id uuid NOT NULL REFERENCES maps ON DELETE CASCADE,
    number bigint NOT NULL,
    data bytea NOT NULL,
    PRIMARY KEY (map_id, number)
);

-- Who the client ids in the changes belong to.
CREATE TABLE clients (
    map_id uuid NOT NULL REFERENCES maps ON DELETE CASCADE,
    client bigint NOT NULL,
    user_id text NOT NULL,
    PRIMARY KEY (map_id, client)
);

CREATE TABLE files (
    map_id uuid NOT NULL REFERENCES maps ON DELETE CASCADE,
    digest bytea NOT NULL CHECK (length(digest) = 32),
    data bytea NOT NULL,
    PRIMARY KEY (map_id, digest)
);
-- Not compressed, so that a part can be read without the rest.
ALTER TABLE files ALTER COLUMN data SET STORAGE EXTERNAL;

-- What tokens said about people.
CREATE TABLE people (
    id text PRIMARY KEY,
    name text NOT NULL,
    organization text
);

-- Who may do what. No foreign key: another service can hold this instead.
CREATE TABLE grants (
    map_id uuid NOT NULL,
    is_organization boolean NOT NULL,
    subject text NOT NULL,
    role text NOT NULL,
    PRIMARY KEY (map_id, is_organization, subject)
);
CREATE UNIQUE INDEX one_owner ON grants (map_id) WHERE role = 'owner';

-- Deleted once it was accepted.
CREATE TABLE invitations (
    id uuid PRIMARY KEY,
    map_id uuid NOT NULL REFERENCES maps ON DELETE CASCADE,
    -- SHA-256, so that the database gives nobody access.
    secret bytea NOT NULL UNIQUE,
    address text NOT NULL,
    role text NOT NULL,
    expires_at timestamptz NOT NULL DEFAULT now() + interval '7 days',
    -- Whoever is accepting it. Nobody else can do so any more.
    claimed_by text
);
CREATE INDEX invitations_map ON invitations (map_id);

CREATE TABLE visits (
    map_id uuid NOT NULL REFERENCES maps ON DELETE CASCADE,
    user_id text NOT NULL,
    -- Comments up to this time are not new to them.
    comments_seen_at timestamptz,
    PRIMARY KEY (map_id, user_id)
);

-- Who has a map open right now, on all servers.
CREATE UNLOGGED TABLE presence (
    connection uuid PRIMARY KEY,
    map_id uuid NOT NULL REFERENCES maps ON DELETE CASCADE,
    user_id text NOT NULL,
    name text NOT NULL,
    selection text[] NOT NULL DEFAULT '{}',
    seen_at timestamptz NOT NULL DEFAULT now()
);
CREATE INDEX presence_map ON presence (map_id);

CREATE TABLE threads (
    id uuid PRIMARY KEY,
    map_id uuid NOT NULL REFERENCES maps ON DELETE CASCADE,
    -- Such as topic/SHEET/ID.
    part text NOT NULL,
    created_at timestamptz NOT NULL DEFAULT now(),
    resolved_by text,
    resolved_at timestamptz
);
CREATE INDEX threads_map ON threads (map_id);

CREATE TABLE comments (
    id uuid PRIMARY KEY,
    thread_id uuid NOT NULL REFERENCES threads ON DELETE CASCADE,
    author text NOT NULL,
    body text NOT NULL,
    mentions text[] NOT NULL DEFAULT '{}',
    created_at timestamptz NOT NULL DEFAULT now(),
    changed_at timestamptz
);
CREATE INDEX comments_thread ON comments (thread_id);
