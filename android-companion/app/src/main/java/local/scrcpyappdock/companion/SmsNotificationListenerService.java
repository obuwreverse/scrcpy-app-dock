package local.scrcpyappdock.companion;

import android.app.Notification;
import android.os.Build;
import android.service.notification.NotificationListenerService;
import android.service.notification.StatusBarNotification;

import org.json.JSONObject;

import java.io.OutputStream;
import java.net.HttpURLConnection;
import java.net.URL;
import java.nio.charset.StandardCharsets;
import java.util.Locale;

public class SmsNotificationListenerService extends NotificationListenerService {
    private static final String BRIDGE_URL = "http://127.0.0.1:27183/sms";

    @Override
    public void onNotificationPosted(StatusBarNotification sbn) {
        Notification notification = sbn.getNotification();
        if (notification == null || notification.extras == null) {
            return;
        }

        CharSequence title = notification.extras.getCharSequence(Notification.EXTRA_TITLE);
        CharSequence text = notification.extras.getCharSequence(Notification.EXTRA_TEXT);
        CharSequence bigText = notification.extras.getCharSequence(Notification.EXTRA_BIG_TEXT);
        String body = firstNonEmpty(bigText, text);
        if (body.isEmpty() || !looksLikeSmsNotification(sbn, notification)) {
            return;
        }

        String appLabel = firstNonEmpty(title, sbn.getPackageName());
        postToDesktop(appLabel, body);
    }

    private boolean looksLikeSmsNotification(StatusBarNotification sbn, Notification notification) {
        String packageName = sbn.getPackageName().toLowerCase(Locale.ROOT);
        if (packageName.contains("mms") || packageName.contains("messaging") || packageName.contains("sms")) {
            return true;
        }

        return Notification.CATEGORY_MESSAGE.equals(notification.category);
    }

    private void postToDesktop(String appLabel, String body) {
        new Thread(() -> {
            HttpURLConnection connection = null;
            try {
                JSONObject payload = new JSONObject();
                payload.put("deviceSerial", Build.MODEL);
                payload.put("appLabel", appLabel);
                payload.put("body", body);

                byte[] bytes = payload.toString().getBytes(StandardCharsets.UTF_8);
                connection = (HttpURLConnection) new URL(BRIDGE_URL).openConnection();
                connection.setRequestMethod("POST");
                connection.setConnectTimeout(1500);
                connection.setReadTimeout(1500);
                connection.setDoOutput(true);
                connection.setRequestProperty("Content-Type", "application/json; charset=utf-8");
                connection.setFixedLengthStreamingMode(bytes.length);

                try (OutputStream output = connection.getOutputStream()) {
                    output.write(bytes);
                }
                connection.getResponseCode();
            } catch (Exception ignored) {
                // Desktop bridge may not be configured yet. Notifications are intentionally not stored.
            } finally {
                if (connection != null) {
                    connection.disconnect();
                }
            }
        }).start();
    }

    private String firstNonEmpty(CharSequence... values) {
        for (CharSequence value : values) {
            if (value != null) {
                String text = value.toString().trim();
                if (!text.isEmpty()) {
                    return text;
                }
            }
        }
        return "";
    }
}
