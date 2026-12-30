typedef struct Database Database;
Database *db_open(void);
void db_close(Database *db);
char *db_buffer(Database *db);
int db_execute(Database *db);
int db_query(Database *db);
int db_rows(Database *db);
long long db_value(Database *db);
