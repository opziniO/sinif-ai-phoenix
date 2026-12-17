#pragma once
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct {
    float x, y, w, h;
    float re_x, re_y;
    float le_x, le_y;
    float nose_x, nose_y;
    float rm_x, rm_y;
    float lm_x, lm_y;
    float score;
} YuFace;

int vb_list_cameras(int* out_indices, int max_count);
void* vb_create_detector(const char* model_path, float score_thresh, float nms_thresh, int top_k);
void vb_destroy_detector(void* det);
void* vb_open_camera(int index, int width, int height);
void vb_close_camera(void* cam);
int vb_read_and_detect(
    void* cam,
    void* det,
    uint8_t* out_rgb,
    int max_w,
    int max_h,
    int* out_w,
    int* out_h,
    uint8_t* out_gray_small,
    int gray_w,
    int gray_h,
    YuFace* out_faces,
    int max_faces
);

#ifdef __cplusplus
}
#endif