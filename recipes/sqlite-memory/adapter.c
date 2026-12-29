// SPDX-License-Identifier: MIT
#include "adapter.h"
#include "sqlite3.h"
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

struct Database {
    sqlite3 *conn;
    long long value;
    char sql[4096];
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

long long db_value(Database *db) { return db->value; }
