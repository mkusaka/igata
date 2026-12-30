// SPDX-License-Identifier: MIT
#include "adapter.h"
#include "sqlite3.h"
#include <stdint.h>
#include <stdlib.h>
#include <string.h>

// SQLite needs a default VFS even for an in-memory pager. This guest never
// opens files. The deterministic time and random callbacks are for tests.
static int deny_open(sqlite3_vfs *v, const char *name, sqlite3_file *f, int flags, int *out) {
    f->pMethods = NULL;
    return SQLITE_CANTOPEN;
}
static int deny_delete(sqlite3_vfs *v, const char *name, int sync) { return SQLITE_READONLY; }
static int no_file(sqlite3_vfs *v, const char *name, int flags, int *exists) {
    *exists = 0;
    return SQLITE_OK;
}
static int deny_path(sqlite3_vfs *v, const char *name, int n, char *path) { return SQLITE_CANTOPEN; }
static int test_random(sqlite3_vfs *v, int n, char *output) { memset(output, 42, n); return n; }
static int no_sleep(sqlite3_vfs *v, int micros) { return 0; }
static int epoch(sqlite3_vfs *v, double *day) { *day = 2440587.5; return SQLITE_OK; }

int sqlite3_os_init(void) {
    static sqlite3_vfs vfs = {
        .iVersion = 1, .szOsFile = sizeof(sqlite3_file), .mxPathname = 512, .zName = "igata",
        .xOpen = deny_open, .xDelete = deny_delete, .xAccess = no_file, .xFullPathname = deny_path,
        .xRandomness = test_random, .xSleep = no_sleep, .xCurrentTime = epoch
    };
    return sqlite3_vfs_register(&vfs, 1);
}
int sqlite3_os_end(void) { return SQLITE_OK; }

enum { SQL_BUFFER_SIZE = 4096, ROW_HEADER_SIZE = 8 };

struct Database {
    sqlite3 *conn;
    long long value;
    char sql[SQL_BUFFER_SIZE];
};

Database *db_open(void) {
    if (sqlite3_initialize() != SQLITE_OK) return NULL;
    Database *db = calloc(1, sizeof *db);
    if (!db) return NULL;
    int flags = SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE | SQLITE_OPEN_MEMORY;
    if (sqlite3_open_v2(":memory:", &db->conn, flags, "igata") != SQLITE_OK) {
        db_close(db);
        return NULL;
    }
    return db;
}

void db_close(Database *db) {
    if (!db) return;
    sqlite3_close_v2(db->conn);
    free(db);
}
char *db_buffer(Database *db) { return db->sql; }

int db_execute(Database *db) {
    return sqlite3_exec(db->conn, db->sql, NULL, NULL, NULL);
}

int db_query(Database *db) {
    sqlite3_stmt *stmt = NULL;
    int rc = sqlite3_prepare_v2(db->conn, db->sql, -1, &stmt, NULL);
    if (rc != SQLITE_OK) return rc;
    if (!stmt) return SQLITE_MISUSE;
    rc = sqlite3_step(stmt);
    if (rc == SQLITE_ROW) {
        if (sqlite3_column_type(stmt, 0) != SQLITE_INTEGER) {
            rc = SQLITE_MISMATCH;
        } else {
            db->value = sqlite3_column_int64(stmt, 0);
            rc = SQLITE_OK;
        }
    }
    int end = sqlite3_finalize(stmt);
    return rc == SQLITE_OK ? end : rc;
}

static int authorize_rows(void *context, int action, const char *a, const char *b,
                          const char *schema, const char *source) {
    (void)context;
    (void)a;
    (void)b;
    (void)schema;
    (void)source;
    switch (action) {
    case SQLITE_SELECT:
    case SQLITE_READ:
    case SQLITE_FUNCTION:
    case SQLITE_RECURSIVE:
        return SQLITE_OK;
    default:
        return SQLITE_DENY;
    }
}

static int empty_sql_tail(const char *tail) {
    for (;;) {
        tail += strspn(tail, " \t\r\n\f;");
        if (!*tail) return 1;
        if (tail[0] == '-' && tail[1] == '-') {
            tail += strcspn(tail, "\n");
        } else if (tail[0] == '/' && tail[1] == '*') {
            const char *end = strstr(tail + 2, "*/");
            if (!end) return 1;
            tail = end + 2;
        } else {
            return 0;
        }
    }
}

static void write_le(unsigned char *out, uint64_t value, size_t count) {
    for (size_t i = 0; i < count; i++) {
        out[i] = (unsigned char)value;
        value >>= 8;
    }
}

static int write_cell(sqlite3_stmt *stmt, int column, unsigned char *out, size_t *used) {
    const int type = sqlite3_column_type(stmt, column);
    const void *data = NULL;
    uint64_t payload = 0;
    size_t prefix = 0, length = 0;
    switch (type) {
    case SQLITE_INTEGER:
        payload = (uint64_t)sqlite3_column_int64(stmt, column);
        prefix = 8;
        break;
    case SQLITE_FLOAT: {
        double number = sqlite3_column_double(stmt, column);
        _Static_assert(sizeof number == sizeof payload, "expected a 64-bit SQLite double");
        memcpy(&payload, &number, sizeof payload);
        prefix = 8;
        break;
    }
    case SQLITE_TEXT:
    case SQLITE_BLOB:
        data = type == SQLITE_TEXT ? (const void *)sqlite3_column_text(stmt, column)
                                   : sqlite3_column_blob(stmt, column);
        length = (size_t)sqlite3_column_bytes(stmt, column);
        if (!data && (length != 0 || sqlite3_errcode(sqlite3_db_handle(stmt)) == SQLITE_NOMEM)) {
            return SQLITE_NOMEM;
        }
        payload = length;
        prefix = 4;
        break;
    case SQLITE_NULL:
        break;
    default:
        return SQLITE_MISMATCH;
    }
    const size_t size = 1 + prefix + length;
    if (size > SQL_BUFFER_SIZE - *used) return SQLITE_TOOBIG;
    unsigned char *cursor = out + *used;
    *cursor++ = (unsigned char)type;
    write_le(cursor, payload, prefix);
    if (length) memcpy(cursor + prefix, data, length);
    *used += size;
    return SQLITE_OK;
}

static int write_rows(sqlite3_stmt *stmt, int width, unsigned char *out) {
    size_t used = ROW_HEADER_SIZE;
    int rc;
    while ((rc = sqlite3_step(stmt)) == SQLITE_ROW) {
        for (int column = 0; column < width; column++) {
            rc = write_cell(stmt, column, out, &used);
            if (rc != SQLITE_OK) return rc;
        }
    }
    if (rc != SQLITE_DONE) return rc;
    write_le(out, used, 4);
    write_le(out + 4, (uint64_t)width, 4);
    return SQLITE_OK;
}

int db_rows(Database *db) {
    if (!db) return SQLITE_MISUSE;
    const char *end = memchr(db->sql, '\0', sizeof db->sql);
    if (!end) return SQLITE_MISUSE;
    // PRAGMA and other operations may have effects even during prepare.
    int rc = sqlite3_set_authorizer(db->conn, authorize_rows, NULL);
    if (rc != SQLITE_OK) return rc;

    sqlite3_stmt *stmt = NULL;
    const char *tail = NULL;
    rc = sqlite3_prepare_v2(db->conn, db->sql, (int)(end - db->sql) + 1, &stmt, &tail);
    if (rc == SQLITE_OK) {
        int width = stmt ? sqlite3_column_count(stmt) : 0;
        if (!width || !sqlite3_stmt_readonly(stmt) || !empty_sql_tail(tail)) {
            rc = SQLITE_MISUSE;
        } else {
            // prepare_v2 retains its own SQL copy. The input buffer is now output.
            rc = write_rows(stmt, width, (unsigned char *)db->sql);
        }
    }
    int finalized = sqlite3_finalize(stmt);
    int restored = sqlite3_set_authorizer(db->conn, NULL, NULL);
    if (rc != SQLITE_OK) return rc;
    return finalized != SQLITE_OK ? finalized : restored;
}

long long db_value(Database *db) { return db->value; }
