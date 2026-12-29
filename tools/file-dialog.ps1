# Fills in the Windows Open or Save dialog that belongs to one process, and confirms it.
param([int]$ProcessId, [string]$Path)
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type @"
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public static class Win {
  [DllImport("user32.dll")] public static extern IntPtr GetWindow(IntPtr h, uint cmd);
  [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr h, EnumProc f, IntPtr l);
  [DllImport("user32.dll")] static extern int GetClassName(IntPtr h, StringBuilder s, int n);
  [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr h);
  [DllImport("user32.dll")] static extern IntPtr GetParent(IntPtr h);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr h);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr h, int m, IntPtr w, IntPtr l);
  [DllImport("user32.dll", EntryPoint = "SendMessageW")] static extern IntPtr Key(IntPtr h, int m, IntPtr w, IntPtr l);
  delegate bool EnumProc(IntPtr h, IntPtr l);
  static string ClassOf(IntPtr h) { var s = new StringBuilder(64); GetClassName(h, s, 64); return s.ToString(); }
  static List<IntPtr> Children(IntPtr h) { var all = new List<IntPtr>(); EnumChildWindows(h, (c, l) => { all.Add(c); return true; }, IntPtr.Zero); return all; }
  // The file name box is the edit inside combo 1148 (Open) or the edit numbered 1001 (Save).
  public static bool Type(IntPtr dialog, string text) {
    foreach (var c in Children(dialog)) {
      if (ClassOf(c) != "Edit" || !IsWindowVisible(c)) continue;
      bool named = GetDlgCtrlID(c) == 1001;
      for (var p = GetParent(c); p != IntPtr.Zero && p != dialog && !named; p = GetParent(p)) named = GetDlgCtrlID(p) == 1148;
      if (!named) continue;
      // Select what is there, then type over it: the Save dialog ignores text that is merely set.
      Key(c, 0x00B1, IntPtr.Zero, (IntPtr)(-1));
      foreach (var ch in text) Key(c, 0x0102, (IntPtr)ch, IntPtr.Zero);
      return true;
    }
    return false;
  }
  public static bool Confirm(IntPtr dialog) {
    foreach (var c in Children(dialog))
      if (GetDlgCtrlID(c) == 1 && ClassOf(c) == "Button" && GetParent(c) == dialog) { PostMessage(c, 0x00F5, IntPtr.Zero, IntPtr.Zero); return true; }
    return false;
  }
}
"@
$auto = [System.Windows.Automation.AutomationElement]
$tree = [System.Windows.Automation.TreeScope]
function Find-By($from, $scope, $property, $value) { $from.FindFirst($scope, (New-Object System.Windows.Automation.PropertyCondition($property, $value))) }

$dialog = $null; $main = $null
for ($i = 0; $i -lt 100 -and -not $dialog; $i++) {
  Start-Sleep -Milliseconds 100
  $all = $auto::RootElement.FindAll($tree::Children, (New-Object System.Windows.Automation.PropertyCondition($auto::ProcessIdProperty, $ProcessId)))
  foreach ($w in $all) {
    if ($w.Current.ClassName -eq '#32770') { $dialog = $w } else { $main = $w; $inside = Find-By $w $tree::Children $auto::ClassNameProperty '#32770'; if ($inside) { $dialog = $inside } }
  }
}
if (-not $dialog) { "no dialog appeared"; exit 1 }
$handle = [IntPtr]$dialog.Current.NativeWindowHandle
$owned = [Win]::GetWindow($handle, 4) -ne [IntPtr]::Zero
Start-Sleep -Milliseconds 700
if (-not [Win]::Type($handle, $Path)) { "no file name box"; exit 1 }
if (-not [Win]::Confirm($handle)) { "no confirm button"; exit 1 }
"dialog '$($dialog.Current.Name)' filled, tied to the window: $owned"
