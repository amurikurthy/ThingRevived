package thing.revived;

import android.companion.AssociationInfo;
import android.companion.CompanionDeviceService;
import android.companion.DevicePresenceEvent;

/** Android binds this while the Car Thing is connected, which also keeps the app from being put to sleep. */
public final class Presence extends CompanionDeviceService {
    @Override public void onDeviceAppeared(AssociationInfo a) { LinkService.start(this); }
    @Override public void onDevicePresenceEvent(DevicePresenceEvent e) {
        if (e.getEvent() == DevicePresenceEvent.EVENT_BT_CONNECTED || e.getEvent() == DevicePresenceEvent.EVENT_BLE_APPEARED) LinkService.start(this);
    }
}
