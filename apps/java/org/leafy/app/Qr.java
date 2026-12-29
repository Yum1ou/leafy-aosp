package org.leafy.app;

import android.graphics.Bitmap;
import com.google.zxing.BinaryBitmap;
import com.google.zxing.DecodeHintType;
import com.google.zxing.RGBLuminanceSource;
import com.google.zxing.ReaderException;
import com.google.zxing.common.HybridBinarizer;
import com.google.zxing.qrcode.QRCodeReader;
import java.util.Map;

/** What a QR code in a picture says; null when there is none. */
final class Qr {
    static String read(Bitmap b) {
        Bitmap s = b.getConfig() == Bitmap.Config.ARGB_8888 ? b : b.copy(Bitmap.Config.ARGB_8888, false);
        int[] px = new int[s.getWidth() * s.getHeight()];
        s.getPixels(px, 0, s.getWidth(), 0, 0, s.getWidth(), s.getHeight());
        RGBLuminanceSource from = new RGBLuminanceSource(s.getWidth(), s.getHeight(), px);
        for (com.google.zxing.LuminanceSource l : new com.google.zxing.LuminanceSource[] {from, from.invert()}) {
            try {
                return new QRCodeReader().decode(new BinaryBitmap(new HybridBinarizer(l)), Map.of(DecodeHintType.TRY_HARDER, true)).getText();
            } catch (ReaderException e) {
                // Not in this one.
            }
        }
        return null;
    }

    private Qr() {}
}
