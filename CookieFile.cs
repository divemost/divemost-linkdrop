// SPDX-License-Identifier: GPL-3.0-or-later
using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Text;

// Offline validation only. Never include a cookie value in a message or log.
internal sealed class CookieFile {
    internal int Active, Expired, Auth, Skipped, Normalized;
    internal readonly List<string> Rows = new List<string>();
    static readonly HashSet<string> AuthNames = new HashSet<string>(StringComparer.Ordinal) {
        "SID", "HSID", "SSID", "APISID", "SAPISID", "__Secure-1PSID", "__Secure-3PSID",
        "__Secure-1PAPISID", "__Secure-3PAPISID", "LOGIN_INFO"
    };
    internal bool Usable { get { return Active > 0 && Auth > 0; } }
    internal string Summary {
        get {
            return (Usable ? "Authentication cookies detected" : "No usable YouTube authentication cookies found") +
                ". Active: " + Active + "; authentication markers: " + Auth + "; expired: " + Expired +
                "; skipped: " + Skipped + "; timestamps normalized: " + Normalized + ".\n" +
                (Usable ? "Local check only. YouTube may still reject or revoke this session." : "Export fresh YouTube cookies from your own signed-in browser session.");
        }
    }
    internal static CookieFile Read(string path) {
        var result = new CookieFile();
        using (var stream = new FileStream(path,FileMode.Open,FileAccess.Read,FileShare.Read))
        using (var reader = new StreamReader(stream, new UTF8Encoding(false, true), true)) {
            if (stream.Length > 4 * 1024 * 1024) throw new IOException("Cookie file is too large. Export only YouTube cookies.");
            string header = reader.ReadLine();
            if (header == null || !(header.StartsWith("# Netscape HTTP Cookie File", StringComparison.Ordinal) || header.StartsWith("# HTTP Cookie File", StringComparison.Ordinal)))
                throw new IOException("Not a Netscape cookie file. Export in Netscape (cookies.txt) format.");
            string line;
            double now = (DateTime.UtcNow - new DateTime(1970,1,1,0,0,0,DateTimeKind.Utc)).TotalSeconds;
            while ((line = reader.ReadLine()) != null) {
                if (String.IsNullOrWhiteSpace(line) || (line.StartsWith("#", StringComparison.Ordinal) && !line.StartsWith("#HttpOnly_", StringComparison.Ordinal))) continue;
                string[] f = line.Split('\t');
                if (f.Length != 7) { result.Skipped++; continue; }
                string domain = f[0].StartsWith("#HttpOnly_", StringComparison.Ordinal) ? f[0].Substring(10) : f[0];
                string host = domain.TrimStart('.').ToLowerInvariant();
                if (!(host == "youtube.com" || host.EndsWith(".youtube.com", StringComparison.Ordinal)) ||
                    (f[1] != "TRUE" && f[1] != "FALSE") || (domain.StartsWith(".") != (f[1] == "TRUE")) ||
                    !f[2].StartsWith("/") || (f[3] != "TRUE" && f[3] != "FALSE") || String.IsNullOrWhiteSpace(f[5]) || f[6].Length == 0) { result.Skipped++; continue; }
                double expiration;
                if (!Double.TryParse(f[4], NumberStyles.AllowDecimalPoint, CultureInfo.InvariantCulture, out expiration) || Double.IsNaN(expiration) || Double.IsInfinity(expiration) || expiration < 0 || expiration > 253402300799d) { result.Skipped++; continue; }
                // Zero denotes a session cookie. Fractional Unix seconds are not valid in MozillaCookieJar.
                if (expiration != 0 && Math.Floor(expiration) <= now) { result.Expired++; continue; }
                string integer = Math.Floor(expiration).ToString("0", CultureInfo.InvariantCulture);
                if (integer != f[4]) result.Normalized++;
                f[4] = integer;
                result.Rows.Add(String.Join("\t", f)); result.Active++;
                if (AuthNames.Contains(f[5])) result.Auth++;
            }
        }
        return result;
    }
    internal void WriteCopy(string path) {
        using (var stream = new FileStream(path, FileMode.CreateNew, FileAccess.Write, FileShare.None))
        using (var writer = new StreamWriter(stream, new UTF8Encoding(false))) {
            writer.NewLine = "\n";
            writer.WriteLine("# Netscape HTTP Cookie File");
            foreach (string row in Rows) writer.WriteLine(row);
        }
    }
}
