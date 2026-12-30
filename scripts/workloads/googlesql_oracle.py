"""Render deterministic integer and NULL cases from the common SQL subset."""

import sqlite3

db = sqlite3.connect(":memory:")
db.execute("CREATE TABLE sample (id INT, g INT, v INT)")
db.executemany(
    "INSERT INTO sample VALUES (?, ?, ?)",
    ((i, i % 4, None if i % 5 == 0 else (i * 13 % 17) - 8) for i in range(24)),
)
for n in range(8):
    queries = [
        f"SELECT id, v * {n} + 7 FROM sample WHERE id >= {n} ORDER BY id",
        f"SELECT g, COUNT(*), COUNT(v), SUM(v), MIN(v), MAX(v) FROM sample WHERE id > {n} GROUP BY g ORDER BY g",
        f"SELECT a.id,b.id FROM sample a LEFT JOIN sample b ON a.id = b.id + {n} WHERE a.id < 12 ORDER BY a.id",
        f"SELECT id, CASE WHEN v < {n} THEN -v ELSE COALESCE(v, 77) END FROM sample ORDER BY id LIMIT 6 OFFSET {n}",
        f"SELECT id FROM sample WHERE v IN (SELECT v FROM sample WHERE id < {n}) ORDER BY id",
        # Keep true, false, and unknown distinct for empty, nullable, and non-null RHS sets.
        f"SELECT id, CASE v NOT IN (SELECT v FROM sample WHERE id >= {n} AND id < {2*n}) "
        "WHEN TRUE THEN 1 WHEN FALSE THEN 0 END FROM sample ORDER BY id",
        f"SELECT id, RANK() OVER (PARTITION BY g ORDER BY v) FROM sample WHERE id >= {n} ORDER BY id",
        f"SELECT id, SUM(v) OVER (ORDER BY id ROWS UNBOUNDED PRECEDING) FROM sample WHERE id >= {n} ORDER BY id",
        f"WITH t AS (SELECT g, SUM(v) AS total FROM sample WHERE id > {n} GROUP BY g) SELECT g,total FROM t ORDER BY total,g",
        f"SELECT id, SUM(v) OVER (PARTITION BY g ORDER BY id ROWS BETWEEN {n} PRECEDING AND 1 FOLLOWING) FROM sample ORDER BY id",
        f"SELECT id, COUNT(v) OVER (ORDER BY id ROWS BETWEEN 1 FOLLOWING AND {n+1} FOLLOWING) FROM sample ORDER BY id",
        f"SELECT id, MIN(id) OVER (ORDER BY v RANGE BETWEEN {n} PRECEDING AND 2 FOLLOWING) FROM sample ORDER BY id",
        f"SELECT id, MAX(id) OVER (ORDER BY v DESC RANGE BETWEEN 2 PRECEDING AND {n} FOLLOWING) FROM sample ORDER BY id",
        f"SELECT id, LAG(v,{n},42) OVER (PARTITION BY g ORDER BY id), LEAD(v,{n}) OVER (ORDER BY id) FROM sample ORDER BY id",
        f"SELECT id, FIRST_VALUE(v) OVER (ORDER BY id ROWS BETWEEN {n} PRECEDING AND 1 PRECEDING) FROM sample ORDER BY id",
        f"SELECT id, LAST_VALUE(v) OVER (ORDER BY id ROWS BETWEEN CURRENT ROW AND {n} FOLLOWING), NTH_VALUE(v,{n+1}) OVER (ORDER BY id) FROM sample ORDER BY id",
        f"SELECT id, NTILE({n+1}) OVER (PARTITION BY g ORDER BY id) FROM sample ORDER BY id",
    ]
    for sql in queries:
        rows = db.execute(sql)
        result = ";".join(
            ",".join("N" if value is None else str(value) for value in row)
            for row in rows
        )
        print(sql, result, sep="\t")
