using System.Runtime.InteropServices;

namespace OpenCodeGoMonitor.Core.Services;

internal static class WinsqliteReader
{
    private const int SqliteOk = 0;
    private const int SqliteRow = 100;
    private const int SqliteDone = 101;
    private const int SqliteOpenReadOnly = 0x1;
    private const int SqliteOpenReadWrite = 0x2;
    private const int BusyTimeoutMilliseconds = 300;

    public static IReadOnlyList<string?> QueryFirstColumn(string databasePath, string sql)
    {
        var results = new List<string?>();
        var rc = sqlite3_open_v2(databasePath, out var database, SqliteOpenReadOnly, IntPtr.Zero);
        if (rc != SqliteOk)
        {
            if (database != IntPtr.Zero)
            {
                sqlite3_close_v2(database);
                database = IntPtr.Zero;
            }

            rc = sqlite3_open_v2(databasePath, out database, SqliteOpenReadWrite, IntPtr.Zero);
        }

        if (rc != SqliteOk)
        {
            if (database != IntPtr.Zero)
            {
                sqlite3_close_v2(database);
            }

            return results;
        }

        try
        {
            sqlite3_busy_timeout(database, BusyTimeoutMilliseconds);

            rc = sqlite3_prepare_v2(database, sql, -1, out var statement, IntPtr.Zero);
            if (rc != SqliteOk)
            {
                return results;
            }

            try
            {
                while (sqlite3_step(statement) == SqliteRow)
                {
                    var text = sqlite3_column_text(statement, 0);
                    results.Add(text == IntPtr.Zero ? null : Marshal.PtrToStringUTF8(text));
                }
            }
            finally
            {
                sqlite3_finalize(statement);
            }
        }
        finally
        {
            sqlite3_close_v2(database);
        }

        return results;
    }

    [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern int sqlite3_open_v2(
        [MarshalAs(UnmanagedType.LPUTF8Str)] string filename,
        out IntPtr database,
        int flags,
        IntPtr vfs);

    [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern int sqlite3_prepare_v2(
        IntPtr database,
        [MarshalAs(UnmanagedType.LPUTF8Str)] string sql,
        int byteCount,
        out IntPtr statement,
        IntPtr tail);

    [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern int sqlite3_step(IntPtr statement);

    [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern IntPtr sqlite3_column_text(IntPtr statement, int columnIndex);

    [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern int sqlite3_finalize(IntPtr statement);

    [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern int sqlite3_close_v2(IntPtr database);

    [DllImport("winsqlite3.dll", CallingConvention = CallingConvention.Cdecl, ExactSpelling = true)]
    private static extern int sqlite3_busy_timeout(IntPtr database, int milliseconds);
}

