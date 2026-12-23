-- One queue request may contain a job for each patch-pinned ABI.
ALTER TABLE build ADD COLUMN target_abi TEXT;
ALTER TABLE build ADD COLUMN target_code INTEGER;
DROP INDEX build_one_active;
CREATE UNIQUE INDEX build_one_active ON build(profile_id, coalesce(target_abi, ''))
    WHERE status IN ('queued','running');
