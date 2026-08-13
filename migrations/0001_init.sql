-- Reaper — single-author microblog schema

CREATE TABLE IF NOT EXISTS profile (
    id           INTEGER PRIMARY KEY DEFAULT 1,
    handle       TEXT NOT NULL DEFAULT 'HexxedBr',
    display_name TEXT NOT NULL DEFAULT 'SHINIGAMI',
    bio          TEXT NOT NULL DEFAULT 'Escrevo em Rust, penso em binário.',
    avatar_url   TEXT,
    banner_url   TEXT,
    location     TEXT,
    birth        TEXT,
    joined_at    TIMESTAMPTZ NOT NULL DEFAULT now(),
    CONSTRAINT profile_singleton CHECK (id = 1)
);

INSERT INTO profile (id) VALUES (1) ON CONFLICT (id) DO NOTHING;

CREATE TABLE IF NOT EXISTS posts (
    id           UUID PRIMARY KEY,
    parent_id    UUID REFERENCES posts(id) ON DELETE CASCADE,
    body         TEXT NOT NULL,
    pinned       BOOLEAN NOT NULL DEFAULT FALSE,
    view_count   BIGINT  NOT NULL DEFAULT 0,
    like_count   BIGINT  NOT NULL DEFAULT 0,
    repost_count BIGINT  NOT NULL DEFAULT 0,
    reply_count  BIGINT  NOT NULL DEFAULT 0,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS posts_parent_idx  ON posts(parent_id);
CREATE INDEX IF NOT EXISTS posts_created_idx ON posts(created_at DESC);

CREATE TABLE IF NOT EXISTS media (
    id         UUID PRIMARY KEY,
    post_id    UUID REFERENCES posts(id) ON DELETE CASCADE,
    url        TEXT NOT NULL,
    mime       TEXT NOT NULL,
    width      INTEGER,
    height     INTEGER,
    alt        TEXT,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS media_post_idx ON media(post_id);

CREATE TABLE IF NOT EXISTS hashtags (
    id  BIGSERIAL PRIMARY KEY,
    tag TEXT NOT NULL UNIQUE
);

CREATE TABLE IF NOT EXISTS post_hashtags (
    post_id    UUID   NOT NULL REFERENCES posts(id)    ON DELETE CASCADE,
    hashtag_id BIGINT NOT NULL REFERENCES hashtags(id) ON DELETE CASCADE,
    PRIMARY KEY (post_id, hashtag_id)
);

CREATE INDEX IF NOT EXISTS post_hashtags_tag_idx ON post_hashtags(hashtag_id);
