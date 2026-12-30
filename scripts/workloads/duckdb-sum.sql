SELECT CASE WHEN sum(i) = 42 THEN 42 ELSE error('wrong sum') END AS total FROM (VALUES (10), (11), (21)) AS t(i)
