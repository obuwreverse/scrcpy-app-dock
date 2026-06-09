package com.scrcpyappdock.bridge;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.pm.ApplicationInfo;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.drawable.BitmapDrawable;
import android.graphics.drawable.Drawable;
import android.net.Uri;
import android.util.Base64;

import java.io.ByteArrayOutputStream;

/**
 * ContentProvider that resolves Android app labels and icons on-device.
 *
 * URI: content://com.scrcpyappdock.bridge/<package_name>
 *
 * Query projection values:
 *   - "label"     → human-readable app name
 *   - "icon_png"  → base64-encoded PNG (192dp × density px)
 */
public class BridgeProvider extends ContentProvider {

    @Override
    public boolean onCreate() {
        return true;
    }

    @Override
    public Cursor query(Uri uri, String[] projection, String selection,
                        String[] selectionArgs, String sortOrder) {
        String pkg = uri.getPathSegments().get(0);
        PackageManager pm = getContext().getPackageManager();
        MatrixCursor cursor = new MatrixCursor(new String[] {"label", "icon_png"});

        try {
            ApplicationInfo appInfo = pm.getApplicationInfo(pkg, 0);
            String label = pm.getApplicationLabel(appInfo).toString();

            String iconBase64 = null;
            try {
                Drawable icon = pm.getApplicationIcon(appInfo);
                Bitmap bitmap;
                if (icon instanceof BitmapDrawable) {
                    bitmap = ((BitmapDrawable) icon).getBitmap();
                } else {
                    float density = getContext().getResources().getDisplayMetrics().density;
                    int size = (int) (192f * density);
                    bitmap = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888);
                    Canvas canvas = new Canvas(bitmap);
                    icon.setBounds(0, 0, size, size);
                    icon.draw(canvas);
                }
                ByteArrayOutputStream baos = new ByteArrayOutputStream();
                bitmap.compress(Bitmap.CompressFormat.PNG, 100, baos);
                iconBase64 = Base64.encodeToString(baos.toByteArray(), Base64.NO_WRAP);
            } catch (Exception e) {
                android.util.Log.w("BridgeProvider", "icon failed for " + pkg, e);
            }

            MatrixCursor.RowBuilder row = cursor.newRow();
            row.add("label", label);
            if (iconBase64 != null) {
                row.add("icon_png", iconBase64);
            }
        } catch (Exception e) {
            android.util.Log.w("BridgeProvider", "query failed for " + pkg, e);
        }

        return cursor;
    }

    @Override public String   getType (Uri uri)                                   { return null; }
    @Override public Uri      insert  (Uri uri, ContentValues values)              { return null; }
    @Override public int      delete  (Uri uri, String sel, String[] selArgs)      { return 0;    }
    @Override public int      update  (Uri uri, ContentValues v, String s, String[] a) { return 0; }
}
