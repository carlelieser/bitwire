-- Schema v32: the final HTTP response's status of a recorded failure
-- (#614), beside `error_detail` in the `error_*` columns, so a 403 and a
-- 410 are told apart by a number and not by the message's text. It is
-- NULL when the failure came from no HTTP response. Jobs stored before
-- this have none.

ALTER TABLE jobs ADD COLUMN error_http_status INTEGER;
