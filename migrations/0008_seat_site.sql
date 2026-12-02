-- AIB 2.0 migration 0008: a seat may be opened as `site` (管理網站, DESIGN-jn-siteseat-08de5-1202
-- r2; ebab8 12-02 00:37). 0007's CHECK lets no site seat be written (the open would 500 after the
-- owner's fingerprint). Rebuilt the way 0007 was: the same columns, rows and index; 0004–0007
-- stay as shipped. Nothing references seat_meta.
CREATE TABLE seat_meta_0008 (
    seat_id      TEXT    NOT NULL PRIMARY KEY REFERENCES seats (seat_id),
    provider     TEXT    NOT NULL CHECK (length(provider) BETWEEN 1 AND 64),
    role         TEXT,
    cwd          TEXT    NOT NULL CHECK (length(cwd) >= 1),
    model        TEXT,
    model_pinned INTEGER NOT NULL CHECK (model_pinned IN (0, 1)),
    resume_id    TEXT    CHECK (resume_id IS NULL OR length(resume_id) >= 1),
    project_uid  TEXT,
    persona_uid  TEXT,
    brain_route  TEXT,
    updated_at   TEXT    NOT NULL,                    -- UTC RFC 3339
    mode         TEXT    CHECK (mode IS NULL OR mode IN ('dgrs', 'safe', 'work', 'host', 'site')),
    axis_id      TEXT    CHECK (axis_id IS NULL OR length(axis_id) BETWEEN 1 AND 64),
    cabin        TEXT    CHECK (cabin IS NULL OR length(cabin) BETWEEN 1 AND 64)
);
INSERT INTO seat_meta_0008 (seat_id, provider, role, cwd, model, model_pinned, resume_id,
                            project_uid, persona_uid, brain_route, updated_at, mode, axis_id, cabin)
    SELECT seat_id, provider, role, cwd, model, model_pinned, resume_id,
           project_uid, persona_uid, brain_route, updated_at, mode, axis_id, cabin
    FROM seat_meta;
DROP INDEX seat_meta_resume;
DROP TABLE seat_meta;
ALTER TABLE seat_meta_0008 RENAME TO seat_meta;
CREATE INDEX seat_meta_resume ON seat_meta (resume_id) WHERE resume_id IS NOT NULL;
