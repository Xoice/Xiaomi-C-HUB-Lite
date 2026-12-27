#include <CoreFoundation/CoreFoundation.h>
#include <IOKit/IOCFPlugIn.h>
#include <IOKit/usb/IOUSBLib.h>

typedef IOUSBInterfaceInterface **Interface;

static int number(io_service_t service, CFStringRef key) {
    CFTypeRef value = IORegistryEntryCreateCFProperty(service, key, NULL, 0);
    int n = -1;
    if (value) {
        if (CFGetTypeID(value) == CFNumberGetTypeID())
            CFNumberGetValue(value, kCFNumberIntType, &n);
        CFRelease(value);
    }
    return n;
}

// Only claim the B03 control interface, leaving audio and consumer keys alone.
IOReturn speaker_find(int vid, const uint16_t *pids, size_t count,
                      Interface *out, uint16_t *pid, uint64_t *registry_id) {
    io_iterator_t iter;
    IOReturn status = IOServiceGetMatchingServices(kIOMainPortDefault,
        IOServiceMatching(kIOUSBInterfaceClassName), &iter);
    if (status) return status;
    status = kIOReturnNoDevice;
    io_service_t service;
    while ((service = IOIteratorNext(iter))) {
        if (number(service, CFSTR("idVendor")) == vid &&
            number(service, CFSTR("bInterfaceNumber")) == 4 &&
            number(service, CFSTR("bInterfaceClass")) == 3) {
            int product = number(service, CFSTR("idProduct"));
            size_t i = 0;
            while (i < count && pids[i] != product) i++;
            if (i < count) {
                *pid = product;
                status = IORegistryEntryGetRegistryEntryID(service, registry_id);
                if (!status && out) {
                    IOCFPlugInInterface **plugin = NULL;
                    SInt32 score;
                    status = IOCreatePlugInInterfaceForService(service,
                        kIOUSBInterfaceUserClientTypeID, kIOCFPlugInInterfaceID, &plugin, &score);
                    if (!status) {
                        status = (*plugin)->QueryInterface(plugin,
                            CFUUIDGetUUIDBytes(kIOUSBInterfaceInterfaceID), (void **)out);
                        (*plugin)->Release(plugin);
                        if (!status) {
                            status = (**out)->USBInterfaceOpen(*out);
                            if (status) (**out)->Release(*out);
                        }
                    }
                }
            }
        }
        IOObjectRelease(service);
        if (!status) break;
    }
    IOObjectRelease(iter);
    return status;
}

IOReturn speaker_report(Interface dev, bool read, uint16_t type, void *data, uint16_t len) {
    IOUSBDevRequest request = {
        .bmRequestType = read ? 0xa1 : 0x21, // HID class, interface recipient
        .bRequest = read ? 1 : 9, // GET_REPORT / SET_REPORT
        .wValue = type << 8, // report ID zero
        .wIndex = 4, .wLength = len, .pData = data
    };
    IOReturn status = (*dev)->ControlRequest(dev, 0, &request);
    if (status) return status;
    return request.wLenDone == len ? 0 : kIOReturnUnderrun;
}

void speaker_close(Interface dev) {
    (*dev)->USBInterfaceClose(dev);
    (*dev)->Release(dev);
}
