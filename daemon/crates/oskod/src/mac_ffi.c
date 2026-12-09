#include <CoreFoundation/CoreFoundation.h>
#include <IOKit/IOKitLib.h>
#include <IOKit/pwr_mgt/IOPMLib.h>
#include <arpa/inet.h>
#include <errno.h>
#include <ifaddrs.h>
#include <libproc.h>
#include <mach/mach.h>
#include <mach/mach_time.h>
#include <math.h>
#include <net/if.h>
#include <net/route.h>
#include <netinet/in.h>
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mount.h>
#include <sys/resource.h>
#include <sys/sysctl.h>
#include <unistd.h>

typedef struct {
    uint32_t user_ticks;
    uint32_t system_ticks;
    uint32_t nice_ticks;
    uint32_t idle_ticks;

    uint64_t app_mem_bytes;
    uint64_t wired_mem_bytes;
    uint64_t compressed_mem_bytes;
    uint64_t cached_mem_bytes;
    uint64_t used_mem_bytes;
    uint64_t physical_mem_bytes;

    uint64_t swap_used_bytes;
    uint64_t swap_total_bytes;

    double load_1m;
    double load_5m;
    double load_15m;

    int32_t mem_pressure;
    int32_t thermal_level;
    int32_t total_cores;
    int32_t efficiency_cores;
    int32_t performance_cores;
    bool cpu_ok;
    bool mem_ok;
} RawHostInfo;

typedef struct {
    uint32_t user_ticks;
    uint32_t system_ticks;
    uint32_t nice_ticks;
    uint32_t idle_ticks;
} RawCoreTicks;

typedef struct {
    char chip_name[128];
    char model_id[64];
    int32_t gpu_cores;
    int64_t boot_ts;
    char adapter_name[128];
    uint32_t adapter_watts;
    bool adapter_ok;
} RawHardwareInfo;

typedef struct {
    double rpm;
    double min_rpm;
    double max_rpm;
} RawFanInfo;

typedef struct {
    double cpu_temp_c;
    double cpu_temp_peak_c;
    bool cpu_temp_ok;

    double gpu_temp_c;
    bool gpu_temp_ok;

    double ssd_temp_c;
    bool ssd_temp_ok;

    double battery_temp_c;
    bool battery_temp_ok;

    double pstr_watts;
    bool pstr_ok;

    double pdtr_watts;
    bool pdtr_ok;

    int32_t fan_count;
    RawFanInfo fans[4];
} RawSmcInfo;

typedef struct {
    double gpu_pct;
    double gpu_renderer_pct;
    double gpu_tiler_pct;
    uint64_t gpu_mem_bytes;
    uint64_t gpu_alloc_mem_bytes;
    bool gpu_ok;
    bool gpu_renderer_ok;
    bool gpu_tiler_ok;

    uint64_t disk_read_bytes;
    uint64_t disk_write_bytes;
    uint64_t disk_total_bytes;
    uint64_t disk_used_bytes;
    uint64_t disk_avail_bytes;
    bool disk_ok;

    uint64_t net_in_bytes;
    uint64_t net_out_bytes;
    char net_interface[32];
    char net_ipv4[48];
    bool net_vpn_active;
    bool net_ok;

    double power_watts;
    bool power_ok;

    double battery_pct;
    bool battery_ok;
    bool charging;
    bool external_power;

    double battery_temp_c;
    bool temp_ok;

    double battery_health_pct;
    bool health_ok;

    uint32_t battery_cycles;
    bool cycles_ok;
    uint32_t battery_design_cycles;
    bool design_cycles_ok;
} RawVitals;

typedef struct {
    int32_t pid;
    int32_t ppid;
    uint32_t uid;
    uint64_t started_us;
    uint64_t cpu_ticks;
    uint64_t mem_bytes;
    uint64_t disk_read_bytes;
    uint64_t disk_write_bytes;
    uint64_t idle_wakeups;
    bool rusage_ok;
    char comm[64];
} RawProcEntry;

typedef struct {
    RawProcEntry *entries;
    int32_t count;
} RawProcList;

double ls_nanos_per_tick(void) {
    mach_timebase_info_data_t tb;
    if (mach_timebase_info(&tb) != KERN_SUCCESS || tb.denom == 0) {
        return 0.0;
    }
    return (double)tb.numer / (double)tb.denom;
}

uint32_t ls_current_uid(void) {
    return (uint32_t)getuid();
}

RawHostInfo ls_read_host(void) {
    RawHostInfo out = {0};
    host_t host = mach_host_self();

    host_cpu_load_info_data_t cpu;
    mach_msg_type_number_t count = HOST_CPU_LOAD_INFO_COUNT;
    if (host_statistics(host, HOST_CPU_LOAD_INFO, (host_info_t)&cpu, &count) == KERN_SUCCESS) {
        out.user_ticks = cpu.cpu_ticks[CPU_STATE_USER];
        out.system_ticks = cpu.cpu_ticks[CPU_STATE_SYSTEM];
        out.nice_ticks = cpu.cpu_ticks[CPU_STATE_NICE];
        out.idle_ticks = cpu.cpu_ticks[CPU_STATE_IDLE];
        out.cpu_ok = true;
    }

    vm_statistics64_data_t vm;
    count = HOST_VM_INFO64_COUNT;
    if (host_statistics64(host, HOST_VM_INFO64, (host_info64_t)&vm, &count) == KERN_SUCCESS) {
        uint64_t page = (uint64_t)vm_kernel_page_size;
        uint64_t internal = (uint64_t)vm.internal_page_count;
        uint64_t purgeable = (uint64_t)vm.purgeable_count;
        uint64_t app_pages = internal > purgeable ? (internal - purgeable) : 0;
        uint64_t wired_pages = (uint64_t)vm.wire_count;
        uint64_t comp_pages = (uint64_t)vm.compressor_page_count;
        uint64_t cached_pages = (uint64_t)vm.external_page_count + purgeable;

        out.app_mem_bytes = app_pages * page;
        out.wired_mem_bytes = wired_pages * page;
        out.compressed_mem_bytes = comp_pages * page;
        out.cached_mem_bytes = cached_pages * page;
        out.used_mem_bytes = (app_pages + wired_pages + comp_pages) * page;
        out.mem_ok = true;
    }
    mach_port_deallocate(mach_task_self(), host);

    uint64_t memsize = 0;
    size_t sz = sizeof(memsize);
    if (sysctlbyname("hw.memsize", &memsize, &sz, NULL, 0) == 0) {
        out.physical_mem_bytes = memsize;
        if (out.used_mem_bytes > memsize) {
            out.used_mem_bytes = memsize;
        }
    }

    struct xsw_usage swap;
    sz = sizeof(swap);
    if (sysctlbyname("vm.swapusage", &swap, &sz, NULL, 0) == 0 && sz == sizeof(swap)) {
        out.swap_used_bytes = swap.xsu_used;
        out.swap_total_bytes = swap.xsu_total;
    }

    int32_t pressure = 1;
    sz = sizeof(pressure);
    if (sysctlbyname("kern.memorystatus_vm_pressure_level", &pressure, &sz, NULL, 0) == 0) {
        out.mem_pressure = pressure;
    } else {
        out.mem_pressure = 1;
    }

    uint32_t thermal_warn = 0;
    if (IOPMGetThermalWarningLevel(&thermal_warn) == kIOReturnSuccess) {
        if (thermal_warn >= 100) out.thermal_level = 3;
        else if (thermal_warn >= 50) out.thermal_level = 2;
        else if (thermal_warn >= 10) out.thermal_level = 1;
        else out.thermal_level = 0;
    }

    double load[3] = {0, 0, 0};
    if (getloadavg(load, 3) == 3) {
        out.load_1m = load[0];
        out.load_5m = load[1];
        out.load_15m = load[2];
    }

    int32_t total = 0;
    sz = sizeof(total);
    if (sysctlbyname("hw.logicalcpu", &total, &sz, NULL, 0) == 0 && total > 0) {
        out.total_cores = total;
    }
    int32_t nlevels = 0;
    sz = sizeof(nlevels);
    if (sysctlbyname("hw.nperflevels", &nlevels, &sz, NULL, 0) == 0 && nlevels >= 2) {
        int32_t p = 0, e = 0;
        sz = sizeof(p);
        sysctlbyname("hw.perflevel0.logicalcpu", &p, &sz, NULL, 0);
        sz = sizeof(e);
        sysctlbyname("hw.perflevel1.logicalcpu", &e, &sz, NULL, 0);
        if (p + e == out.total_cores && p > 0 && e > 0) {
            out.performance_cores = p;
            out.efficiency_cores = e;
        }
    }
    return out;
}

int32_t ls_read_per_core(RawCoreTicks *out_cores, int32_t max_cores) {
    if (!out_cores || max_cores <= 0) return 0;
    host_t host = mach_host_self();
    natural_t cpu_count = 0;
    processor_info_array_t info = NULL;
    mach_msg_type_number_t info_count = 0;

    kern_return_t kr = host_processor_info(host, PROCESSOR_CPU_LOAD_INFO, &cpu_count, &info, &info_count);
    mach_port_deallocate(mach_task_self(), host);
    if (kr != KERN_SUCCESS || !info) return 0;

    int32_t count = (int32_t)cpu_count < max_cores ? (int32_t)cpu_count : max_cores;
    for (int32_t i = 0; i < count; i++) {
        int32_t base = i * CPU_STATE_MAX;
        out_cores[i].user_ticks = (uint32_t)info[base + CPU_STATE_USER];
        out_cores[i].system_ticks = (uint32_t)info[base + CPU_STATE_SYSTEM];
        out_cores[i].nice_ticks = (uint32_t)info[base + CPU_STATE_NICE];
        out_cores[i].idle_ticks = (uint32_t)info[base + CPU_STATE_IDLE];
    }
    vm_deallocate(mach_task_self(), (vm_address_t)info, info_count * sizeof(integer_t));
    return count;
}

static bool cf_dict_i64(CFDictionaryRef dict, const char *key_c, int64_t *out_val) {
    if (!dict) return false;
    CFStringRef key = CFStringCreateWithCString(kCFAllocatorDefault, key_c, kCFStringEncodingUTF8);
    if (!key) return false;
    CFTypeRef val = CFDictionaryGetValue(dict, key);
    CFRelease(key);
    if (!val || CFGetTypeID(val) != CFNumberGetTypeID()) return false;
    return CFNumberGetValue((CFNumberRef)val, kCFNumberSInt64Type, out_val);
}

static bool cf_dict_bool(CFDictionaryRef dict, const char *key_c, bool *out_val) {
    if (!dict) return false;
    CFStringRef key = CFStringCreateWithCString(kCFAllocatorDefault, key_c, kCFStringEncodingUTF8);
    if (!key) return false;
    CFTypeRef val = CFDictionaryGetValue(dict, key);
    CFRelease(key);
    if (!val || CFGetTypeID(val) != CFBooleanGetTypeID()) return false;
    *out_val = CFBooleanGetValue((CFBooleanRef)val);
    return true;
}

static CFDictionaryRef cf_dict_subdict(CFDictionaryRef dict, const char *key_c) {
    if (!dict) return NULL;
    CFStringRef key = CFStringCreateWithCString(kCFAllocatorDefault, key_c, kCFStringEncodingUTF8);
    if (!key) return NULL;
    CFTypeRef val = CFDictionaryGetValue(dict, key);
    CFRelease(key);
    if (!val || CFGetTypeID(val) != CFDictionaryGetTypeID()) return NULL;
    return (CFDictionaryRef)val;
}

static bool cf_dict_str(CFDictionaryRef dict, const char *key_c, char *out_buf, size_t cap) {
    if (!dict || !out_buf || cap < 2) return false;
    out_buf[0] = '\0';
    CFStringRef key = CFStringCreateWithCString(kCFAllocatorDefault, key_c, kCFStringEncodingUTF8);
    if (!key) return false;
    CFTypeRef val = CFDictionaryGetValue(dict, key);
    CFRelease(key);
    if (!val || CFGetTypeID(val) != CFStringGetTypeID()) return false;
    if (!CFStringGetCString((CFStringRef)val, out_buf, (CFIndex)cap, kCFStringEncodingUTF8)) {
        out_buf[0] = '\0';
        return false;
    }
    out_buf[cap - 1] = '\0';
    return true;
}

static void read_active_network_info(char *if_buf, size_t if_cap, char *ip_buf, size_t ip_cap, bool *vpn_active) {
    if (if_buf && if_cap > 0) if_buf[0] = '\0';
    if (ip_buf && ip_cap > 0) ip_buf[0] = '\0';
    *vpn_active = false;

    struct ifaddrs *ifaddr = NULL;
    if (getifaddrs(&ifaddr) != 0 || !ifaddr) return;

    // Prefer en0 (primary Wi-Fi/Ethernet), fallback to any active en*
    int best_priority = -1;
    for (struct ifaddrs *ifa = ifaddr; ifa != NULL; ifa = ifa->ifa_next) {
        if (!ifa->ifa_name || !ifa->ifa_addr) continue;
        unsigned int flags = ifa->ifa_flags;
        if ((flags & IFF_UP) == 0 || (flags & IFF_RUNNING) == 0) continue;

        if (ifa->ifa_addr->sa_family == AF_INET) {
            struct sockaddr_in *sin = (struct sockaddr_in *)ifa->ifa_addr;
            char addr_str[INET_ADDRSTRLEN] = {0};
            if (!inet_ntop(AF_INET, &sin->sin_addr, addr_str, sizeof(addr_str))) continue;
            if (strncmp(addr_str, "127.", 4) == 0 || strncmp(addr_str, "169.254.", 8) == 0) continue;

            if (strncmp(ifa->ifa_name, "utun", 4) == 0) {
                *vpn_active = true;
                continue;
            }
            if (strncmp(ifa->ifa_name, "en", 2) == 0) {
                int prio = (strcmp(ifa->ifa_name, "en0") == 0) ? 2 : 1;
                if (prio > best_priority) {
                    best_priority = prio;
                    if (if_buf && if_cap > 0) strlcpy(if_buf, ifa->ifa_name, if_cap);
                    if (ip_buf && ip_cap > 0) strlcpy(ip_buf, addr_str, ip_cap);
                }
            }
        }
    }
    freeifaddrs(ifaddr);
}

static void read_disk_capacity(uint64_t *total_out, uint64_t *used_out, uint64_t *avail_out) {
    *total_out = 0;
    *used_out = 0;
    *avail_out = 0;
    struct statfs st;
    if (statfs("/System/Volumes/Data", &st) != 0 && statfs("/", &st) != 0) {
        return;
    }
    uint64_t bsize = (uint64_t)st.f_bsize;
    uint64_t total = (uint64_t)st.f_blocks * bsize;
    uint64_t avail = (uint64_t)st.f_bavail * bsize;
    *total_out = total;
    *avail_out = avail;
    *used_out = total > avail ? (total - avail) : 0;
}

RawHardwareInfo ls_read_hardware_info(void) {
    RawHardwareInfo info = {0};

    size_t sz = sizeof(info.chip_name) - 1;
    if (sysctlbyname("machdep.cpu.brand_string", info.chip_name, &sz, NULL, 0) != 0) {
        strlcpy(info.chip_name, "Apple Silicon", sizeof(info.chip_name));
    } else {
        info.chip_name[sizeof(info.chip_name) - 1] = '\0';
    }
    sz = sizeof(info.model_id) - 1;
    if (sysctlbyname("hw.model", info.model_id, &sz, NULL, 0) != 0) {
        strlcpy(info.model_id, "Mac", sizeof(info.model_id));
    } else {
        info.model_id[sizeof(info.model_id) - 1] = '\0';
    }
    struct timeval boottime = {0};
    sz = sizeof(boottime);
    if (sysctlbyname("kern.boottime", &boottime, &sz, NULL, 0) == 0) {
        info.boot_ts = (int64_t)boottime.tv_sec;
    }

    // GPU core count via IOAccelerator / AGXAccelerator
    io_iterator_t iter = 0;
    if (IOServiceGetMatchingServices(kIOMainPortDefault, IOServiceMatching("IOAccelerator"), &iter) == KERN_SUCCESS) {
        io_object_t svc;
        while ((svc = IOIteratorNext(iter)) != 0) {
            CFTypeRef cntRef = IORegistryEntryCreateCFProperty(svc, CFSTR("gpu-core-count"), kCFAllocatorDefault, 0);
            if (cntRef && CFGetTypeID(cntRef) == CFNumberGetTypeID()) {
                int64_t c = 0;
                if (CFNumberGetValue((CFNumberRef)cntRef, kCFNumberSInt64Type, &c) && c > info.gpu_cores) {
                    info.gpu_cores = (int32_t)c;
                }
            }
            if (cntRef) CFRelease(cntRef);
            IOObjectRelease(svc);
        }
        IOObjectRelease(iter);
    }

    // Adapter details via AppleSmartBattery
    io_service_t batt = IOServiceGetMatchingService(kIOMainPortDefault, IOServiceMatching("AppleSmartBattery"));
    if (batt != 0) {
        CFMutableDictionaryRef props = NULL;
        if (IORegistryEntryCreateCFProperties(batt, &props, kCFAllocatorDefault, 0) == KERN_SUCCESS && props) {
            CFDictionaryRef ad = cf_dict_subdict(props, "AdapterDetails");
            if (ad) {
                int64_t watts = 0;
                if (cf_dict_i64(ad, "Watts", &watts) && watts > 0) {
                    info.adapter_watts = (uint32_t)watts;
                    info.adapter_ok = true;
                }
                cf_dict_str(ad, "Name", info.adapter_name, sizeof(info.adapter_name));
            }
            CFRelease(props);
        }
        IOObjectRelease(batt);
    }

    return info;
}

typedef struct { char major, minor, build, reserved[1]; uint16_t release; } SmcVers;
typedef struct { uint16_t version, length; uint32_t cpuPLimit, gpuPLimit, memPLimit; } SmcPLimit;
typedef struct { uint32_t dataSize, dataType; uint8_t dataAttributes; } SmcKeyInfo;
typedef struct {
    uint32_t key;
    SmcVers vers;
    SmcPLimit pLimitData;
    SmcKeyInfo keyInfo;
    uint8_t result, status, data8;
    uint32_t data32;
    uint8_t bytes[32];
} SmcKeyData;

static uint32_t smc_fourcc(const char *s) {
    return ((uint32_t)(uint8_t)s[0] << 24)
        | ((uint32_t)(uint8_t)s[1] << 16)
        | ((uint32_t)(uint8_t)s[2] << 8)
        | (uint32_t)(uint8_t)s[3];
}

static bool smc_read_float(io_connect_t conn, const char *key, double *out_val) {
    SmcKeyData in = {0}, out = {0};
    in.key = smc_fourcc(key);
    in.data8 = 9; // kSMCGetKeyInfo
    size_t sz = sizeof(out);
    if (IOConnectCallStructMethod(conn, 2, &in, sizeof(in), &out, &sz) != KERN_SUCCESS ||
        sz != sizeof(out) || out.result != 0 || out.keyInfo.dataSize == 0) {
        return false;
    }
    uint32_t dt = out.keyInfo.dataType;
    uint32_t dsize = out.keyInfo.dataSize;
    in.keyInfo.dataSize = dsize;
    in.data8 = 5; // kSMCReadKey
    memset(&out, 0, sizeof(out));
    sz = sizeof(out);
    if (IOConnectCallStructMethod(conn, 2, &in, sizeof(in), &out, &sz) != KERN_SUCCESS ||
        sz != sizeof(out) || out.result != 0) {
        return false;
    }
    if (dt == smc_fourcc("flt ") && dsize >= 4) {
        float f = 0.0f;
        memcpy(&f, out.bytes, 4);
        if (!isfinite(f)) return false;
        *out_val = (double)f;
        return true;
    }
    if (dt == smc_fourcc("sp78") && dsize >= 2) {
        int16_t raw = (int16_t)((out.bytes[0] << 8) | out.bytes[1]);
        *out_val = (double)raw / 256.0;
        return true;
    }
    if (dt == smc_fourcc("fpe2") && dsize >= 2) {
        uint16_t raw = (uint16_t)((out.bytes[0] << 8) | out.bytes[1]);
        *out_val = (double)raw / 4.0;
        return true;
    }
    if (dt == smc_fourcc("ui8 ") && dsize >= 1) {
        *out_val = (double)out.bytes[0];
        return true;
    }
    return false;
}

RawSmcInfo ls_read_smc(void) {
    RawSmcInfo out = {0};
    io_service_t svc = IOServiceGetMatchingService(kIOMainPortDefault, IOServiceMatching("AppleSMC"));
    if (svc == 0) return out;
    io_connect_t conn = 0;
    if (IOServiceOpen(svc, mach_task_self(), 0, &conn) != KERN_SUCCESS) {
        IOObjectRelease(svc);
        return out;
    }
    IOObjectRelease(svc);

    // Fans
    double fnum = 0;
    if (smc_read_float(conn, "FNum", &fnum) && isfinite(fnum) && fnum >= 1.0 && fnum <= 16.0) {
        int n = (int)fnum;
        if (n > 4) n = 4;
        for (int i = 0; i < n; i++) {
            char kAc[5] = {'F', (char)('0' + i), 'A', 'c', 0};
            char kMn[5] = {'F', (char)('0' + i), 'M', 'n', 0};
            char kMx[5] = {'F', (char)('0' + i), 'M', 'x', 0};
            double rpm = 0, mn = 0, mx = 0;
            if (smc_read_float(conn, kAc, &rpm) && isfinite(rpm)) {
                if (!smc_read_float(conn, kMn, &mn) || !isfinite(mn)) mn = 0.0;
                if (!smc_read_float(conn, kMx, &mx) || !isfinite(mx)) mx = 0.0;
                out.fans[out.fan_count].rpm = rpm >= 0.0 ? rpm : 0.0;
                out.fans[out.fan_count].min_rpm = mn >= 0.0 ? mn : 0.0;
                out.fans[out.fan_count].max_rpm = mx > 0.0 ? mx : 5500.0;
                out.fan_count++;
            }
        }
    }

    // CPU Die Temperatures (Apple M1/M2/M3/M4 keys)
    const char *cpu_keys[] = {"Tp01", "Tp05", "Tp09", "Tp0D", "Tp0T", "Tp0f", "Tp0j", "Tp0n", "Te05", "Te0L", NULL};
    double c_sum = 0, c_peak = 0;
    int c_cnt = 0;
    for (int i = 0; cpu_keys[i]; i++) {
        double t = 0;
        if (smc_read_float(conn, cpu_keys[i], &t) && t >= 15.0 && t <= 125.0) {
            c_sum += t;
            if (t > c_peak) c_peak = t;
            c_cnt++;
        }
    }
    if (c_cnt > 0) {
        out.cpu_temp_c = c_sum / (double)c_cnt;
        out.cpu_temp_peak_c = c_peak;
        out.cpu_temp_ok = true;
    }

    // GPU Die Temperatures
    const char *gpu_keys[] = {"Tg05", "Tg0D", "Tg0L", "Tg0T", "Tg0f", "Tg0j", NULL};
    double g_sum = 0;
    int g_cnt = 0;
    for (int i = 0; gpu_keys[i]; i++) {
        double t = 0;
        if (smc_read_float(conn, gpu_keys[i], &t) && t >= 15.0 && t <= 125.0) {
            g_sum += t;
            g_cnt++;
        }
    }
    if (g_cnt > 0) {
        out.gpu_temp_c = g_sum / (double)g_cnt;
        out.gpu_temp_ok = true;
    }

    // SSD NAND Temperature
    const char *ssd_keys[] = {"TH0a", "TH0b", "TH0c", NULL};
    double s_sum = 0;
    int s_cnt = 0;
    for (int i = 0; ssd_keys[i]; i++) {
        double t = 0;
        if (smc_read_float(conn, ssd_keys[i], &t) && t >= 10.0 && t <= 95.0) {
            s_sum += t;
            s_cnt++;
        }
    }
    if (s_cnt > 0) {
        out.ssd_temp_c = s_sum / (double)s_cnt;
        out.ssd_temp_ok = true;
    }

    // Battery Temperature via SMC TB0T/TB1T
    const char *bat_keys[] = {"TB0T", "TB1T", NULL};
    double b_sum = 0;
    int b_cnt = 0;
    for (int i = 0; bat_keys[i]; i++) {
        double t = 0;
        if (smc_read_float(conn, bat_keys[i], &t) && t >= 10.0 && t <= 75.0) {
            b_sum += t;
            b_cnt++;
        }
    }
    if (b_cnt > 0) {
        out.battery_temp_c = b_sum / (double)b_cnt;
        out.battery_temp_ok = true;
    }

    // System Total Power (PSTR) & DC Input Power (PDTR)
    double pstr = 0, pdtr = 0;
    if (smc_read_float(conn, "PSTR", &pstr) && pstr > 0.5 && pstr < 300.0) {
        out.pstr_watts = pstr;
        out.pstr_ok = true;
    }
    if (smc_read_float(conn, "PDTR", &pdtr) && pdtr > 0.5 && pdtr < 300.0) {
        out.pdtr_watts = pdtr;
        out.pdtr_ok = true;
    }

    IOServiceClose(conn);
    return out;
}

static bool read_network_totals(uint64_t *in_bytes, uint64_t *out_bytes) {
    *in_bytes = 0;
    *out_bytes = 0;
    int mib[6] = {CTL_NET, PF_ROUTE, 0, 0, NET_RT_IFLIST2, 0};
    uint8_t *buf = NULL;
    size_t len = 0;

    for (int attempt = 0; attempt < 4; attempt++) {
        if (sysctl(mib, 6, NULL, &len, NULL, 0) != 0 || len == 0) return false;
        size_t alloc_len = len + len / 4 + 4096;
        buf = (uint8_t *)malloc(alloc_len);
        if (!buf) return false;
        len = alloc_len;
        if (sysctl(mib, 6, buf, &len, NULL, 0) == 0) break;
        int err = errno;
        free(buf);
        buf = NULL;
        if (err != ENOMEM) return false;
    }
    if (!buf) return false;

    // NET_RT_IFLIST2 interleaves RTM_IFINFO2 (if_msghdr2) and RTM_NEWADDR (ifa_msghdr, smaller than if_msghdr).
    // All routing messages share the common 4-byte header: uint16_t msglen, uint8_t version, uint8_t type.
    _Static_assert(offsetof(struct if_msghdr2, ifm_msglen) == 0, "unexpected ifm_msglen offset");
    _Static_assert(offsetof(struct if_msghdr2, ifm_type) == 3, "unexpected ifm_type offset");
    size_t offset = 0;
    while (offset + 4 <= len) {
        uint16_t msglen = 0;
        memcpy(&msglen, buf + offset, sizeof(msglen));
        uint8_t msgtype = buf[offset + 3];
        if (msglen < 4 || offset + msglen > len) break;
        if (msgtype == RTM_IFINFO2 && msglen >= sizeof(struct if_msghdr2)) {
            struct if_msghdr2 msg;
            memcpy(&msg, buf + offset, sizeof(msg));
            if ((msg.ifm_flags & IFF_LOOPBACK) == 0) {
                char ifname[IF_NAMESIZE + 1] = {0};
                if (if_indextoname(msg.ifm_index, ifname) != NULL) {
                    if (strncmp(ifname, "en", 2) == 0) {
                        *in_bytes += msg.ifm_data.ifi_ibytes;
                        *out_bytes += msg.ifm_data.ifi_obytes;
                    }
                }
            }
        }
        offset += msglen;
    }
    free(buf);
    return true;
}

RawVitals ls_read_vitals(void) {
    RawVitals v = {0};

    // 1. GPU via IOAccelerator
    io_iterator_t iter = 0;
    if (IOServiceGetMatchingServices(kIOMainPortDefault, IOServiceMatching("IOAccelerator"), &iter) == KERN_SUCCESS) {
        io_object_t svc;
        while ((svc = IOIteratorNext(iter)) != 0) {
            CFTypeRef statsRef = IORegistryEntryCreateCFProperty(svc, CFSTR("PerformanceStatistics"), kCFAllocatorDefault, 0);
            if (statsRef && CFGetTypeID(statsRef) == CFDictionaryGetTypeID()) {
                CFDictionaryRef stats = (CFDictionaryRef)statsRef;
                int64_t util = 0;
                if (cf_dict_i64(stats, "Device Utilization %", &util)) {
                    double pct = (double)util;
                    if (!v.gpu_ok || pct > v.gpu_pct) {
                        v.gpu_pct = pct;
                        v.gpu_ok = true;
                    }
                }
                int64_t rend = 0;
                if (cf_dict_i64(stats, "Renderer Utilization %", &rend)) {
                    double pct = (double)rend;
                    if (!v.gpu_renderer_ok || pct > v.gpu_renderer_pct) {
                        v.gpu_renderer_pct = pct;
                        v.gpu_renderer_ok = true;
                    }
                }
                int64_t tiler = 0;
                if (cf_dict_i64(stats, "Tiler Utilization %", &tiler)) {
                    double pct = (double)tiler;
                    if (!v.gpu_tiler_ok || pct > v.gpu_tiler_pct) {
                        v.gpu_tiler_pct = pct;
                        v.gpu_tiler_ok = true;
                    }
                }
                int64_t mem = 0;
                if (cf_dict_i64(stats, "In use system memory", &mem) && mem > 0) {
                    v.gpu_mem_bytes += (uint64_t)mem;
                }
                int64_t amem = 0;
                if (cf_dict_i64(stats, "Alloc system memory", &amem) && amem > 0) {
                    v.gpu_alloc_mem_bytes += (uint64_t)amem;
                }
            }
            if (statsRef) CFRelease(statsRef);
            IOObjectRelease(svc);
        }
        IOObjectRelease(iter);
    }

    // 2. Disk via IOBlockStorageDriver
    iter = 0;
    if (IOServiceGetMatchingServices(kIOMainPortDefault, IOServiceMatching("IOBlockStorageDriver"), &iter) == KERN_SUCCESS) {
        io_object_t svc;
        while ((svc = IOIteratorNext(iter)) != 0) {
            CFTypeRef statsRef = IORegistryEntryCreateCFProperty(svc, CFSTR("Statistics"), kCFAllocatorDefault, 0);
            if (statsRef && CFGetTypeID(statsRef) == CFDictionaryGetTypeID()) {
                CFDictionaryRef stats = (CFDictionaryRef)statsRef;
                int64_t r = 0, w = 0;
                if (cf_dict_i64(stats, "Bytes (Read)", &r) && r >= 0) {
                    v.disk_read_bytes += (uint64_t)r;
                    v.disk_ok = true;
                }
                if (cf_dict_i64(stats, "Bytes (Write)", &w) && w >= 0) {
                    v.disk_write_bytes += (uint64_t)w;
                    v.disk_ok = true;
                }
            }
            if (statsRef) CFRelease(statsRef);
            IOObjectRelease(svc);
        }
        IOObjectRelease(iter);
    }

    // 2.5 Disk Capacity (APFS Data volume)
    read_disk_capacity(&v.disk_total_bytes, &v.disk_used_bytes, &v.disk_avail_bytes);

    // 3. Network via PF_ROUTE + active interface/IP/VPN detection
    v.net_ok = read_network_totals(&v.net_in_bytes, &v.net_out_bytes);
    read_active_network_info(v.net_interface, sizeof(v.net_interface), v.net_ipv4, sizeof(v.net_ipv4), &v.net_vpn_active);

    // 4. Battery & System Power Telemetry via AppleSmartBattery
    io_service_t batt = IOServiceGetMatchingService(kIOMainPortDefault, IOServiceMatching("AppleSmartBattery"));
    if (batt != 0) {
        CFMutableDictionaryRef props = NULL;
        if (IORegistryEntryCreateCFProperties(batt, &props, kCFAllocatorDefault, 0) == KERN_SUCCESS && props) {
            int64_t cur = 0, max_c = 0;
            if (cf_dict_i64(props, "CurrentCapacity", &cur) && cf_dict_i64(props, "MaxCapacity", &max_c) && max_c > 0) {
                v.battery_pct = 100.0 * (double)cur / (double)max_c;
                v.battery_ok = true;
            }
            cf_dict_bool(props, "IsCharging", &v.charging);
            cf_dict_bool(props, "ExternalConnected", &v.external_power);

            int64_t temp = 0;
            if (cf_dict_i64(props, "Temperature", &temp) && temp > 0) {
                v.battery_temp_c = (double)temp / 100.0;
                v.temp_ok = true;
            }
            int64_t cycles = 0;
            if (cf_dict_i64(props, "CycleCount", &cycles) && cycles >= 0) {
                v.battery_cycles = (uint32_t)cycles;
                v.cycles_ok = true;
            }
            int64_t dcycles = 0;
            if (cf_dict_i64(props, "DesignCycleCount9C", &dcycles) && dcycles > 0) {
                v.battery_design_cycles = (uint32_t)dcycles;
                v.design_cycles_ok = true;
            }
            int64_t design = 0, raw_max = 0;
            CFDictionaryRef bdata = cf_dict_subdict(props, "BatteryData");
            if (!cf_dict_i64(props, "DesignCapacity", &design) && bdata) {
                cf_dict_i64(bdata, "DesignCapacity", &design);
            }
            if (design > 0) {
                if (bdata && cf_dict_i64(bdata, "NominalChargeCapacity", &raw_max) && raw_max > 0) {
                    // Matches macOS System Settings battery health
                } else if (!cf_dict_i64(props, "AppleRawMaxCapacity", &raw_max) && bdata) {
                    cf_dict_i64(bdata, "AppleRawMaxCapacity", &raw_max);
                }
                if (raw_max > 0) {
                    double health = 100.0 * (double)raw_max / (double)design;
                    v.battery_health_pct = health > 100.0 ? 100.0 : health;
                    v.health_ok = true;
                }
            }

            // Real-time system watts: prefer Apple Silicon PowerTelemetryData.SystemLoad (mW, works even on AC!)
            CFDictionaryRef ptd = cf_dict_subdict(props, "PowerTelemetryData");
            int64_t sys_load_mw = 0;
            if (ptd && cf_dict_i64(ptd, "SystemLoad", &sys_load_mw) && sys_load_mw > 0) {
                v.power_watts = (double)sys_load_mw / 1000.0;
                v.power_ok = true;
            } else {
                int64_t volt = 0, amp = 0;
                if (cf_dict_i64(props, "Voltage", &volt) &&
                    (cf_dict_i64(props, "InstantAmperage", &amp) || cf_dict_i64(props, "Amperage", &amp)) &&
                    volt > 0 && amp < 0) {
                    v.power_watts = (double)volt * (-(double)amp) / 1000000.0;
                    v.power_ok = true;
                }
            }
            CFRelease(props);
        }
        IOObjectRelease(batt);
    }

    return v;
}

RawProcList ls_snapshot_processes(void) {
    RawProcList out = {NULL, 0};
    int mib[4] = {CTL_KERN, KERN_PROC, KERN_PROC_ALL, 0};
    struct kinfo_proc *raw = NULL;
    size_t sz = 0;

    for (int attempt = 0; attempt < 4; attempt++) {
        if (sysctl(mib, 4, NULL, &sz, NULL, 0) != 0) return out;
        sz += sz / 4 + 16 * sizeof(struct kinfo_proc);
        raw = (struct kinfo_proc *)malloc(sz);
        if (!raw) return out;
        if (sysctl(mib, 4, raw, &sz, NULL, 0) == 0) break;
        int err = errno;
        free(raw);
        raw = NULL;
        if (err != ENOMEM) return out;
    }
    if (!raw || sz < sizeof(struct kinfo_proc)) {
        free(raw);
        return out;
    }

    size_t raw_count = sz / sizeof(struct kinfo_proc);
    RawProcEntry *entries = (RawProcEntry *)calloc(raw_count, sizeof(RawProcEntry));
    if (!entries) {
        free(raw);
        return out;
    }

    int32_t count = 0;
    for (size_t i = 0; i < raw_count; i++) {
        int32_t pid = raw[i].kp_proc.p_pid;
        if (pid <= 0) continue;

        RawProcEntry *e = &entries[count++];
        e->pid = pid;
        e->ppid = raw[i].kp_eproc.e_ppid;
        e->uid = (uint32_t)raw[i].kp_eproc.e_ucred.cr_uid;

        uint64_t sec = raw[i].kp_proc.p_starttime.tv_sec > 0 ? (uint64_t)raw[i].kp_proc.p_starttime.tv_sec : 0;
        uint64_t usec = raw[i].kp_proc.p_starttime.tv_usec > 0 ? (uint64_t)raw[i].kp_proc.p_starttime.tv_usec : 0;
        e->started_us = sec * 1000000ULL + usec;
        strlcpy(e->comm, raw[i].kp_proc.p_comm, sizeof(e->comm));

        struct rusage_info_v4 usage;
        if (proc_pid_rusage(pid, RUSAGE_INFO_V4, (rusage_info_t *)&usage) == 0) {
            e->cpu_ticks = usage.ri_user_time + usage.ri_system_time;
            e->mem_bytes = usage.ri_phys_footprint;
            e->disk_read_bytes = usage.ri_diskio_bytesread;
            e->disk_write_bytes = usage.ri_diskio_byteswritten;
            e->idle_wakeups = usage.ri_pkg_idle_wkups + usage.ri_interrupt_wkups;
            e->rusage_ok = true;
        }
    }

    free(raw);
    out.entries = entries;
    out.count = count;
    return out;
}

void ls_free_processes(RawProcList list) {
    if (list.entries) free(list.entries);
}

bool ls_proc_name(int32_t pid, char *buf, uint32_t cap) {
    if (!buf || cap < 2 || pid <= 0) return false;
    buf[0] = '\0';
    int ret = proc_name(pid, buf, cap);
    buf[cap - 1] = '\0';
    return ret > 0 && buf[0] != '\0';
}

bool ls_proc_path(int32_t pid, char *buf, uint32_t cap) {
    if (!buf || cap < PROC_PIDPATHINFO_MAXSIZE || pid <= 0) return false;
    buf[0] = '\0';
    int ret = proc_pidpath(pid, buf, cap);
    buf[cap - 1] = '\0';
    return ret > 0 && buf[0] != '\0';
}

bool ls_proc_cwd(int32_t pid, char *buf, uint32_t cap) {
    if (!buf || cap < 2 || pid <= 0) return false;
    struct proc_vnodepathinfo vpi;
    int ret = proc_pidinfo(pid, PROC_PIDVNODEPATHINFO, 0, &vpi, sizeof(vpi));
    if (ret != (int)sizeof(vpi) || vpi.pvi_cdir.vip_path[0] == '\0') return false;
    strlcpy(buf, vpi.pvi_cdir.vip_path, cap);
    return true;
}

bool ls_proc_cmdline(int32_t pid, char *buf, uint32_t cap) {
    if (!buf || cap < 2 || pid <= 0) return false;
    buf[0] = '\0';
    int mib[3] = {CTL_KERN, KERN_PROCARGS2, pid};
    size_t size = 0;
    if (sysctl(mib, 3, NULL, &size, NULL, 0) != 0 || size <= sizeof(int)) return false;
    if (size > 256 * 1024) size = 256 * 1024;
    char *raw = (char *)malloc(size);
    if (!raw) return false;
    if (sysctl(mib, 3, raw, &size, NULL, 0) != 0 || size <= sizeof(int)) {
        free(raw);
        return false;
    }
    int argc = 0;
    memcpy(&argc, raw, sizeof(argc));
    if (argc <= 0 || argc > 512) {
        free(raw);
        return false;
    }
    size_t pos = sizeof(int);
    while (pos < size && raw[pos] != '\0') pos++;
    while (pos < size && raw[pos] == '\0') pos++;

    size_t out_pos = 0;
    int parsed = 0;
    while (pos < size && parsed < argc && out_pos + 1 < cap) {
        const char *arg = raw + pos;
        size_t arg_len = strnlen(arg, size - pos);
        if (parsed > 0 && out_pos + 1 < cap) buf[out_pos++] = ' ';
        if (arg_len == 0) {
            // Preserve empty argv[i] placeholder and MUST increment parsed so loop never reads into envp[].
            if (out_pos + 2 < cap) {
                buf[out_pos++] = '"';
                buf[out_pos++] = '"';
            }
            buf[out_pos] = '\0';
            pos += 1;
            parsed++;
            continue;
        }
        size_t copy_len = arg_len;
        if (out_pos + copy_len >= cap) copy_len = cap - 1 - out_pos;
        memcpy(buf + out_pos, arg, copy_len);
        out_pos += copy_len;
        buf[out_pos] = '\0';
        pos += arg_len + 1;
        parsed++;
    }
    free(raw);
    return out_pos > 0;
}
