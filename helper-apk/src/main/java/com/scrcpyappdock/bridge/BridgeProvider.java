package com.scrcpyappdock.bridge;

import android.content.ContentProvider;
import android.content.ContentValues;
import android.content.pm.ApplicationInfo;
import android.content.pm.PackageManager;
import android.database.Cursor;
import android.database.MatrixCursor;
import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.drawable.AdaptiveIconDrawable;
import android.graphics.drawable.BitmapDrawable;
import android.graphics.drawable.Drawable;
import android.net.Uri;

import java.io.File;
import java.io.FileOutputStream;

/**
 * ContentProvider that resolves Android app labels and icons on-device.
 *
 * URI: content://com.scrcpyappdock.bridge/<package_name>
 *
 * Query projection values:
 *   - "label"     → human-readable app name in the current system language
 *   - "icon_path" → writes a PNG to /data/local/tmp/ and returns the path
 *
 * The caller should adb pull the icon file and then adb shell rm it.
 */
public class BridgeProvider extends ContentProvider {

    @Override
    public boolean onCreate() {
        return true;
    }

    @Override
    public Cursor query(Uri uri, String[] projection, String selection,
                        String[] selectionArgs, String sortOrder) {
        // URI path segment = package name
        String pkg = uri.getPathSegments().get(0);
        PackageManager pm = getContext().getPackageManager();
        MatrixCursor cursor = new MatrixCursor(new String[] {"label", "icon_path"});

        try {
            ApplicationInfo appInfo = pm.getApplicationInfo(pkg, 0);
            String label = pm.getApplicationLabel(appInfo).toString();

            // --- Render icon to PNG -----------------------------------------------
            Drawable icon = pm.getApplicationIcon(appInfo);
            Bitmap bitmap;
            if (icon instanceof BitmapDrawable) {
                bitmap = ((BitmapDrawable) icon).getBitmap();
            } else {
                // AdaptiveIconDrawable or other vector drawable — render to bitmap
                float density = getContext().getResources().getDisplayMetrics().density;
                int size = (int) (192f * density);
                bitmap = Bitmap.createBitmap(size, size, Bitmap.Config.ARGB_8888);
                Canvas canvas = new Canvas(bitmap);
                icon.setBounds(0, 0, size, size);
                icon.draw(canvas);
            }

            String safePkg = pkg.replaceAll("[^a-zA-Z0-9._]", "_");
            File iconFile = new File("/data/local/tmp", "scrcpy_icon_" + safePkg + ".png");
            FileOutputStream fos = new FileOutputStream(iconFile);
            bitmap.compress(Bitmap.CompressFormat.PNG, 100, fos);
            fos.close();
            // ------------------------------------------------------------------------

            MatrixCursor.RowBuilder row = cursor.newRow();
            row.add("label", label);
            row.add("icon_path", iconFile.getAbsolutePath());
        } catch (Exception ignored) {
            // Return empty cursor — caller will see no results and fall back
        }

        return cursor;
    }

    @Override public String   getType (Uri uri)                                   { return null; }
    @Override public Uri      insert  (Uri uri, ContentValues values)              { return null; }
    @Override public int      delete  (Uri uri, String sel, String[] selArgs)      { return 0;    }
    @Override public int      update  (Uri uri, ContentValues v, String s, String[] a) { return 0; }
}
