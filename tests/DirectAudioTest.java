import cloud.gitwide.ampverse.downloader.DirectAudio;
import com.sun.net.httpserver.HttpServer;
import java.net.*;
import java.io.*;
import java.util.*;

public class DirectAudioTest {
 static int checks;
 static void require(boolean value,String description){if(!value)throw new AssertionError(description);checks++;}
 interface Operation {void run()throws Exception;}
 static void fails(Operation call,String description)throws Exception{try{call.run();throw new AssertionError(description);}catch(IOException expected){checks++;}}
 public static void main(String[] args)throws Exception{
  HttpServer server=HttpServer.create(new InetSocketAddress("127.0.0.1",0),0);
  byte[] audio=new byte[1024];for(int i=0;i<audio.length;i++)audio[i]=(byte)i;
  server.createContext("/track.wav",exchange->{exchange.getResponseHeaders().set("Content-Type","audio/wav");exchange.sendResponseHeaders(200,audio.length);try(OutputStream out=exchange.getResponseBody()){out.write(audio);}catch(IOException ignored){}});
  server.createContext("/fake.mp3",exchange->{exchange.getResponseHeaders().set("Content-Type","text/html");exchange.sendResponseHeaders(200,4);try(OutputStream out=exchange.getResponseBody()){out.write(new byte[4]);}});
  server.createContext("/empty.mp3",exchange->{exchange.getResponseHeaders().set("Content-Type","audio/mpeg");exchange.sendResponseHeaders(200,-1);exchange.close();});
  server.createContext("/large.mp3",exchange->{exchange.getResponseHeaders().set("Content-Type","audio/mpeg");exchange.sendResponseHeaders(200,536870913L);exchange.close();});
  server.createContext("/redirect.wav",exchange->{exchange.getResponseHeaders().set("Location","/track.wav");exchange.sendResponseHeaders(302,-1);exchange.close();});
  server.start();String base="http://127.0.0.1:"+server.getAddress().getPort();
  try{
   require(new DirectAudio().resolve(base+"/track.wav").equals("track.wav"),"resolve audio metadata");
   ByteArrayOutputStream out=new ByteArrayOutputStream();long[] progress={0};long size=new DirectAudio().fetch(base+"/track.wav",out,(n,total)->progress[0]=n);
   require(size==audio.length&&Arrays.equals(audio,out.toByteArray())&&progress[0]==size,"stream exact bytes with pushed progress");
   fails(()->new DirectAudio().resolve(base+"/page.html"),"reject page extension");
   fails(()->new DirectAudio().resolve(base+"/fake.mp3"),"reject HTML masquerading as audio");
   fails(()->new DirectAudio().fetch(base+"/empty.mp3",new ByteArrayOutputStream(),(n,t)->{}),"reject empty fetch");
   fails(()->new DirectAudio().fetch(base+"/large.mp3",new ByteArrayOutputStream(),(n,t)->{}),"reject oversized source without buffering");
   fails(()->new DirectAudio().resolve("file:///track.wav"),"reject local-file protocol");
   require(new DirectAudio().resolve(base+"/redirect.wav").equals("track.wav"),"explicit redirect retains audio validation");
   DirectAudio canceled=new DirectAudio();canceled.cancel();fails(()->canceled.resolve(base+"/track.wav"),"canceled work does not connect");
   System.out.println("PASS "+checks+" Android provider transport contracts (JVM loopback; not Android device acceptance)");
  }finally{server.stop(0);}
 }
}
