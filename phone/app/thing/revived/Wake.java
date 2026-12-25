package thing.revived;

import android.bluetooth.BluetoothDevice;
import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;

/** The Car Thing connected, or the phone restarted, or the app was updated. */
public final class Wake extends BroadcastReceiver {
    @Override public void onReceive(Context c, Intent i) {
        if (BluetoothDevice.ACTION_ACL_CONNECTED.equals(i.getAction())) {
            BluetoothDevice d = i.getParcelableExtra(BluetoothDevice.EXTRA_DEVICE, BluetoothDevice.class), ours = Hub.of(c).carThing();
            if (d == null || ours == null || !ours.getAddress().equals(d.getAddress())) return;
        }
        LinkService.start(c);
    }
}
