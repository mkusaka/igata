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
        f"SELECT id, RANK() OVER (PARTITION BY g ORDER BY v) FROM sample WHERE id >= {n} ORDER BY id",
        f"SELECT id, SUM(v) OVER (ORDER BY id ROWS UNBOUNDED PRECEDING) FROM sample WHERE id >= {n} ORDER BY id",
        f"WITH t AS (SELECT g, SUM(v) AS total FROM sample WHERE id > {n} GROUP BY g) SELECT g,total FROM t ORDER BY total,g",
    ]
    for sql in queries:
        rows = db.execute(sql)
        result = ";".join(
            ",".join("N" if value is None else str(value) for value in row)
            for row in rows
        )
        print(sql, result, sep="\t")
