#ifndef FUKIDASHI_MOBILE_NATIVE_H
#define FUKIDASHI_MOBILE_NATIVE_H

#ifdef __cplusplus
extern "C" {
#endif

/* Pass one UTF-8 desktop-bridge JSON request. Free the returned JSON string
 * with fuki_free. A null return indicates allocation failure. */
char *fuki_run(const char *json_request);
void fuki_free(char *owned_string);

#ifdef __cplusplus
}
#endif

#endif
