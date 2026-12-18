package cloud.gitwide.ampverse.downloader;

import android.content.*;
import android.os.*;
import java.io.File;
import java.util.function.Consumer;
import org.json.*;

final class ZipCall implements ServiceConnection {
    private final DownloadActivity app;
    private final Handler main = new Handler(Looper.getMainLooper());
    private boolean bound;
    private final Bundle data = new Bundle();
    private Consumer<JSONObject> callback;
    private final Runnable timeout = () -> error("Provider timed out.");

    ZipCall(DownloadActivity app) { this.app=app; }

    void start(String key, String verb, String url, String id, File out, Consumer<JSONObject> done) {
        cancel();
        callback=done;
        try {
            Class<?> type = "inspect".equals(verb) ? ZipWorker.Inspect.class :
                    "ping".equals(verb) ? ZipWorker.Check.class :
                    "fetch".equals(verb) ? ZipWorker.Fetch.class : ZipWorker.class;
            data.clear();
            data.putString("key",key);
            data.putString("request",new JSONObject().put("verb",verb).put("url",url).put("id",id).toString());
            if(out!=null) data.putString("output",out.getAbsolutePath());
            bound=app.bindService(new Intent(app,type),this,Context.BIND_AUTO_CREATE);
            if(!bound) error("Cannot start this provider.");
            else main.postDelayed(timeout,"ping".equals(verb)?30000:180000);
        } catch(Exception e) { error("Cannot start this provider."); }
    }

    @Override public void onServiceConnected(ComponentName n, IBinder binder) {
        if (!bound) return;
        Message m=Message.obtain();
        m.setData(data);
        m.replyTo=new Messenger(new Handler(Looper.getMainLooper(),reply->{
            try { finish(new JSONObject(reply.getData().getString("json",""))); }
            catch(JSONException e) { error("Could not read the provider reply."); }
            return true;
        }));
        try { new Messenger(binder).send(m); }
        catch(RemoteException e){error("Cannot reach this provider.");}
    }

    @Override public void onServiceDisconnected(ComponentName n){error("Provider closed.");}
    @Override public void onBindingDied(ComponentName n){error("Provider closed.");}
    @Override public void onNullBinding(ComponentName n){error("Provider unavailable.");}
    void cancel() {
        callback=null;
        main.removeCallbacks(timeout);
        if(bound){bound=false;app.unbindService(this);}
    }
    private void finish(JSONObject result) {
        Consumer<JSONObject> done=callback;
        cancel();
        if(done!=null&&!app.closed) done.accept(result);
    }
    private void error(String text) {
        JSONObject result=new JSONObject();
        try { result.put("error",text); } catch(JSONException ignored){}
        finish(result);
    }
}
