using System.ComponentModel;
using System.Runtime.InteropServices;
using System.Security.Cryptography;
using System.Text;

namespace OpenCodeGoMonitor.Core.Settings;

internal static class DpapiSecretProtector
{
    private const int CryptProtectUiForbidden = 0x1;

    public static string Protect(string plaintext)
    {
        if (string.IsNullOrEmpty(plaintext))
        {
            throw new ArgumentException("待加密内容不能为空。", nameof(plaintext));
        }

        var data = Encoding.UTF8.GetBytes(plaintext);
        var input = new DataBlob { CbData = data.Length, PbData = Marshal.AllocHGlobal(data.Length) };
        try
        {
            Marshal.Copy(data, 0, input.PbData, data.Length);
            if (!CryptProtectData(ref input, "OpenCodeGoMonitor", IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, CryptProtectUiForbidden, out var output))
            {
                throw new Win32Exception(Marshal.GetLastWin32Error());
            }

            try
            {
                return Convert.ToBase64String(CopyOutput(output));
            }
            finally
            {
                LocalFree(output.PbData);
            }
        }
        finally
        {
            if (input.PbData != IntPtr.Zero)
            {
                Marshal.FreeHGlobal(input.PbData);
            }
        }
    }

    public static string? TryUnprotect(string? protectedBase64)
    {
        if (string.IsNullOrWhiteSpace(protectedBase64))
        {
            return null;
        }

        try
        {
            var data = Convert.FromBase64String(protectedBase64);
            var input = new DataBlob { CbData = data.Length, PbData = Marshal.AllocHGlobal(data.Length) };
            try
            {
                Marshal.Copy(data, 0, input.PbData, data.Length);
                if (!CryptUnprotectData(ref input, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, CryptProtectUiForbidden, out var output))
                {
                    return null;
                }

                try
                {
                    return Encoding.UTF8.GetString(CopyOutput(output));
                }
                finally
                {
                    LocalFree(output.PbData);
                }
            }
            finally
            {
                if (input.PbData != IntPtr.Zero)
                {
                    Marshal.FreeHGlobal(input.PbData);
                }
            }
        }
        catch (Exception exception) when (exception is FormatException or Win32Exception or CryptographicException)
        {
            return null;
        }
    }

    private static byte[] CopyOutput(DataBlob output)
    {
        var bytes = new byte[output.CbData];
        Marshal.Copy(output.PbData, bytes, 0, output.CbData);
        return bytes;
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct DataBlob
    {
        public int CbData;
        public IntPtr PbData;
    }

    [DllImport("crypt32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool CryptProtectData(
        ref DataBlob dataIn,
        string? description,
        IntPtr optionalEntropy,
        IntPtr reserved,
        IntPtr promptStruct,
        int flags,
        out DataBlob dataOut);

    [DllImport("crypt32.dll", SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool CryptUnprotectData(
        ref DataBlob dataIn,
        IntPtr description,
        IntPtr optionalEntropy,
        IntPtr reserved,
        IntPtr promptStruct,
        int flags,
        out DataBlob dataOut);

    [DllImport("kernel32.dll")]
    private static extern IntPtr LocalFree(IntPtr memory);
}

