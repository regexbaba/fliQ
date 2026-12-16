using System;
using System.Runtime.InteropServices;
using System.Runtime.InteropServices.ComTypes;

// Windows PowerShell 5.1 compiles this helper in memory.
public static class FliqDevShortcut
{
    [StructLayout(LayoutKind.Sequential, Pack = 4)]
    struct PropertyKey
    {
        public Guid Format;
        public uint Id;
    }

    [StructLayout(LayoutKind.Explicit, Size = 24)]
    struct PropVariant
    {
        [FieldOffset(0)] public ushort Type;
        [FieldOffset(8)] public IntPtr String;
    }

    [ComImport, Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99"),
     InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IPropertyStore
    {
        void GetCount(out uint count);
        void GetAt(uint index, out PropertyKey key);
        void GetValue(ref PropertyKey key, out PropVariant value);
        void SetValue(ref PropertyKey key, ref PropVariant value);
        void Commit();
    }

    public static void SetAppId(string path, string appId)
    {
        var clsid = new Guid("00021401-0000-0000-C000-000000000046");
        var link = Activator.CreateInstance(Type.GetTypeFromCLSID(clsid));
        var key = new PropertyKey {
            Format = new Guid("9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3"), Id = 5
        };
        var value = new PropVariant {
            Type = (ushort)VarEnum.VT_LPWSTR,
            String = Marshal.StringToCoTaskMemUni(appId)
        };
        try
        {
            var file = (IPersistFile)link;
            file.Load(path, 2); // STGM_READWRITE
            var store = (IPropertyStore)link;
            store.SetValue(ref key, ref value);
            store.Commit();
            file.Save(path, true);
        }
        finally
        {
            Marshal.FreeCoTaskMem(value.String);
            Marshal.FinalReleaseComObject(link);
        }
    }
}
