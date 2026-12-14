/*
 * A bit rate in kbps for the LHDC V5 encoder, outside its table of nine
 * rates (developer mode, issue #897). The encoder core sizes its frames for
 * any rate (lv5e_enc_set_bitrate); only lhdcv5_api.c's wrapper takes table
 * indexes. This sets the wrapper's target the way its own
 * encoder_set_target_bitrate_inx does, so the next encode call resizes the
 * frames and the frames per packet.
 *
 * After this, index calls (lhdcv5_enc_set_bitrate_index, ABR) see the next
 * table rate up: the caller makes none while a set rate is in use.
 */

#include "lhdcv5_int.h"

/* lhdcv5_api.c's own value, defined there only */
#define LHDC_ENC_TYPE_LHDC 1u

int32_t bc_lhdcv5_enc_set_bitrate_kbps(lhdcv5_enc_t *h, uint32_t kbps) {
  if (h == NULL) {
    return LHDC_FRET_INVALID_HANDLE_CB;
  }
  if (h->enc_type != LHDC_ENC_TYPE_LHDC) {
    return LHDC_FRET_INVALID_CODEC;
  }
  /* lv5e_enc_set_bitrate takes 0..=1000000 bps */
  if (kbps == 0 || kbps > 1000) {
    return LHDC_FRET_INVALID_INPUT_PARAM;
  }
  if (h->enc.last_bitrate != kbps) {
    h->enc.last_bitrate = kbps;
    h->enc.update_frame_info = true;
  }
  return LHDC_FRET_SUCCESS;
}
