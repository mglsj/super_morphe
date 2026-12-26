-- An agent token without an expiry date works until it is revoked.
ALTER TABLE agent_credentials ADD COLUMN expires INTEGER;
UPDATE agent_credentials SET expires = expires_at;
ALTER TABLE agent_credentials DROP COLUMN expires_at;
ALTER TABLE agent_credentials RENAME COLUMN expires TO expires_at;
