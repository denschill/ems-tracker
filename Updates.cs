using System;
using System.Diagnostics;
using System.Net.Http;
using System.Text.RegularExpressions;
using System.Windows;
using System.Windows.Controls;
using System.IO;

[assembly:System.Reflection.AssemblyVersion("1.0.0.0")]
[assembly:System.Reflection.AssemblyInformationalVersion("1.0.0-beta")]
partial class Tracker {
    const string Current = "v1.0.0-beta";
    static bool Newer(string tag) {
        Version version;
        var parts = tag.TrimStart('v').Split('-');
        if (!Version.TryParse(parts[0], out version)) return false;
        var current = new Version(1,0,0);
        return version > current || (version == current && parts.Length == 1);
    }

    async void CheckUpdates() {
        try {
            string repo;
            using (var reader = new StreamReader(typeof(Tracker).Assembly.GetManifestResourceStream("repository.txt")))
                repo = reader.ReadToEnd().Trim();
            if (!Regex.IsMatch(repo, @"^[A-Za-z0-9-]+/ems-tracker$")) return;
            using (var client = new HttpClient { Timeout = TimeSpan.FromSeconds(6) }) {
                client.DefaultRequestHeaders.UserAgent.ParseAdd("EMS-Tracker/1.0.0-beta");
                var data = await client.GetStringAsync("https://api.github.com/repos/" + repo + "/releases?per_page=10");
                foreach (Match match in Regex.Matches(data, @"""tag_name""\s*:\s*""(v?\d+\.\d+\.\d+(?:-[\w.-]+)?)""")) {
                    if (!Newer(match.Groups[1].Value)) continue;
                    var link = M<Button>("update");
                    link.Visibility = Visibility.Visible;
                    Click("update", () => Process.Start("https://github.com/" + repo + "/releases"));
                    break;
                }
            }
        } catch (HttpRequestException) {} catch (System.Threading.Tasks.TaskCanceledException) {}
    }
}

