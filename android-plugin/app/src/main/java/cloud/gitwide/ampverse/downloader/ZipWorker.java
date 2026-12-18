package cloud.gitwide.ampverse.downloader;

import android.app.Service;
import android.content.Intent;
import android.os.*;
import com.chaquo.python.Python;
import com.chaquo.python.android.AndroidPlatform;
import java.io.File;
import org.json.JSONObject;

/** Single-use interpreter. Only the Downloader can bind this service. */
public class ZipWorker extends Service {
    private boolean started;
    public static final class Fetch extends ZipWorker {}
    public static final class Inspect extends ZipWorker {}
    public static final class Check extends ZipWorker {}

    @Override public IBinder onBind(Intent intent) {
        return new Messenger(new Handler(Looper.getMainLooper(), incoming -> {
            if (started) return true;
            started = true;
            Bundle data = incoming.getData();
            Messenger client = incoming.replyTo;
            new Thread(() -> runProvider(data,client),"provider").start();
            return true;
        })).getBinder();
    }

    private void runProvider(Bundle data, Messenger client) {
        String reply;
        try {
            String key = data.getString("key","");
            if (!key.matches("[a-f0-9-]{36}")) throw new IllegalArgumentException();
            File dir = new File(getFilesDir(),key);
            Python.start(new AndroidPlatform(this));
            reply = Python.getInstance().getModule("amp_runner").callAttr("invoke",
                    dir.getAbsolutePath(),data.getString("request"),data.getString("output","")).toString();
            if (reply.length()>450000) throw new IllegalArgumentException();
        } catch (Throwable error) {
            reply = "{\"ok\":false,\"error\":\"Provider failed. Check the ZIP and the link.\"}";
        }
        try {
            Message message = Message.obtain();
            message.getData().putString("json",reply);
            client.send(message);
        } catch (RemoteException ignored) {
            android.os.Process.killProcess(android.os.Process.myPid());
        }
    }

    @Override public boolean onUnbind(Intent intent) {
        android.os.Process.killProcess(android.os.Process.myPid());
        return false;
    }
}
