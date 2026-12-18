package cloud.gitwide.ampverse.downloader;

import java.io.*;
import java.nio.file.Files;
import java.util.*;
import java.util.zip.*;
import org.json.*;

final class ProviderArchive {
    private ProviderArchive() {}

    static JSONObject extract(InputStream source, File root) throws Exception {
        if (source == null || !root.mkdir()) throw new IOException("Cannot open this ZIP.");
        try (ZipInputStream zip = new ZipInputStream(new BufferedInputStream(source))) {
            String folder = null;
            byte[] buffer = new byte[32768];
            long bytes = 0;
            int entries = 0;
            ZipEntry entry;
            while ((entry = zip.getNextEntry()) != null) {
                String path = entry.getName();
                String[] parts = path.split("/", -1);
                if (++entries > 12000 || path.length() > 512 || parts.length < 2 ||
                        path.contains("\\") || path.contains(":") || parts.length > 40)
                    throw new IOException("Choose a ZIP with one provider folder.");
                for (int i=0; i<parts.length; i++)
                    if (parts[i].equals(".") || parts[i].equals("..") ||
                            (parts[i].isEmpty() && i != parts.length-1))
                        throw new IOException("Unsafe folder in this ZIP.");
                if (folder == null) folder = parts[0];
                if (!folder.equals(parts[0])) throw new IOException("Install one provider at a time.");
                if (entry.isDirectory()) {
                    if (zip.read() != -1) throw new IOException("Invalid folder.");
                    continue;
                }
                if (path.toLowerCase(Locale.ROOT).matches(".*\\.(exe|dll|so|pyd|dylib|apk|dex|pyc|jar|bat|cmd)$"))
                    throw new IOException("This provider contains desktop or native tools. Choose a Python-only ZIP.");
                File file = new File(root, path.substring(folder.length()+1));
                Files.createDirectories(file.getParentFile().toPath());
                if (!file.createNewFile()) throw new IOException("Repeated file in ZIP.");
                try (OutputStream out = new FileOutputStream(file)) {
                    int n;
                    while ((n=zip.read(buffer)) != -1) {
                        bytes += n;
                        if (bytes > 96000000L) throw new IOException("Provider exceeds 96 MB.");
                        out.write(buffer,0,n);
                    }
                }
            }
            File manifest = new File(root,"provider.json");
            if (!manifest.isFile() || manifest.length()>65536 || !new File(root,"main.py").isFile())
                throw new IOException("The ZIP needs provider.json and main.py.");
            JSONObject info = new JSONObject(new String(Files.readAllBytes(manifest.toPath()), java.nio.charset.StandardCharsets.UTF_8));
            JSONArray hosts = info.getJSONArray("hosts");
            if (!"python".equals(info.optString("amp_runtime")) ||
                    !info.getString("name").matches("[A-Za-z0-9][A-Za-z0-9 _.-]{0,63}") ||
                    !info.getJSONArray("run").toString().equals("[\"python\",\"main.py\"]") ||
                    hosts.length()==0 || hosts.length()>64)
                throw new IOException("Choose a Python provider that runs main.py.");
            for(int i=0;i<hosts.length();i++)
                if(!hosts.getString(i).matches("(\\*\\.)?[a-z0-9.-]{1,253}"))
                    throw new IOException("Check the list of supported websites.");
            return info;
        } catch (Exception error) {
            remove(root);
            throw error;
        }
    }

    static void remove(File root) {
        File[] children = root.listFiles();
        if (children != null) for (File child : children) remove(child);
        root.delete();
    }
}
