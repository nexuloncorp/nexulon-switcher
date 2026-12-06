using System;
using System.Diagnostics;
using System.IO;
using System.Reflection;
using System.Security.AccessControl;
using System.Security.Principal;
using System.Text;
using System.Windows.Forms;

// Thin setup shell: the MSI is embedded as a managed resource, extracted to a
// private temp folder, and handed to Windows Installer. The MSI stays the unit
// of installation, so Apps & Features shows one entry and same-version rebuilds
// keep using its major-upgrade table instead of Burn's bundle versioning.
internal static class Program
{
    private const string ResourceName = "NexulonSwitcher.msi";

    [STAThread]
    private static int Main(string[] args)
    {
        string folder = Path.Combine(
            Path.GetTempPath(),
            "Nexulon Switcher Setup",
            Guid.NewGuid().ToString("N"));
        string msi = Path.Combine(folder, "Nexulon Switcher Setup.msi");

        try
        {
            DirectoryInfo directory = Directory.CreateDirectory(folder);

            // A standard user can approve elevation with an administrator's
            // credentials; that elevated msiexec runs as a different account and
            // must still be able to read the payload from this user's temp.
            try
            {
                DirectorySecurity security = directory.GetAccessControl();
                SecurityIdentifier everyone = new SecurityIdentifier(WellKnownSidType.WorldSid, null);
                security.AddAccessRule(new FileSystemAccessRule(
                    everyone,
                    FileSystemRights.ReadAndExecute,
                    InheritanceFlags.ContainerInherit | InheritanceFlags.ObjectInherit,
                    PropagationFlags.None,
                    AccessControlType.Allow));
                directory.SetAccessControl(security);
            }
            catch
            {
                // The default temp ACL still works for the usual same-user case.
            }

            using (Stream input = Assembly.GetExecutingAssembly().GetManifestResourceStream(ResourceName))
            {
                if (input == null)
                {
                    MessageBox.Show(
                        "The installer payload is missing from this build.",
                        "Nexulon Switcher Setup",
                        MessageBoxButtons.OK,
                        MessageBoxIcon.Error);
                    return 1603;
                }

                using (FileStream output = File.Create(msi))
                {
                    input.CopyTo(output);
                }
            }

            StringBuilder command = new StringBuilder();
            command.Append("/i \"").Append(msi).Append('"');
            foreach (string arg in args)
            {
                command.Append(' ').Append(Quote(arg));
            }

            ProcessStartInfo info = new ProcessStartInfo("msiexec.exe", command.ToString());
            info.UseShellExecute = true;
            info.WorkingDirectory = folder;

            using (Process process = Process.Start(info))
            {
                if (process == null)
                {
                    return 1603;
                }

                process.WaitForExit();
                return process.ExitCode;
            }
        }
        catch (System.ComponentModel.Win32Exception error)
        {
            // 1223 means the elevation prompt was declined; stay quiet.
            if (error.NativeErrorCode != 1223)
            {
                MessageBox.Show(
                    error.Message,
                    "Nexulon Switcher Setup",
                    MessageBoxButtons.OK,
                    MessageBoxIcon.Error);
            }

            return error.NativeErrorCode;
        }
        catch (Exception error)
        {
            MessageBox.Show(
                error.Message,
                "Nexulon Switcher Setup",
                MessageBoxButtons.OK,
                MessageBoxIcon.Error);
            return 1603;
        }
        finally
        {
            try
            {
                Directory.Delete(folder, true);
            }
            catch
            {
                // Windows Installer may still hold the file; the temp folder is
                // safe to leave behind and Windows cleans it up later.
            }
        }
    }

    private static string Quote(string value)
    {
        if (value.Length == 0)
        {
            return "\"\"";
        }

        if (value.IndexOf(' ') < 0 && value.IndexOf('"') < 0)
        {
            return value;
        }

        return "\"" + value.Replace("\"", "\\\"") + "\"";
    }
}
