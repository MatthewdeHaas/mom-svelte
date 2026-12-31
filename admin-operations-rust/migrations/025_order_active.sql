-- 025_order_active.sql
--
-- Soft delete for orders. Mirrors `company.active` / `recipe.active`:
-- a deactivated order keeps its row and history but is hidden from
-- list views, status counts, exports and the client portal unless the
-- caller explicitly asks for inactive rows.
ALTER TABLE "order" ADD COLUMN IF NOT EXISTS active BOOLEAN NOT NULL DEFAULT TRUE;
