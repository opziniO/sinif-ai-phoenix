#include "vision_bridge.h"

#include <fcntl.h>
#include <linux/videodev2.h>
#include <sys/ioctl.h>
#include <unistd.h>

#include <algorithm>
#include <cstdio>
#include <cstring>

#include <opencv2/core.hpp>
#include <opencv2/imgproc.hpp>
#include <opencv2/objdetect.hpp>
#include <opencv2/videoio.hpp>

struct DetectorHolder {
    cv::Ptr<cv::FaceDetectorYN> det;
};

extern "C" int vb_list_cameras(int* out_indices, int max_count) {
    int count = 0;
    for (int i = 0; i < 10 && count < max_count; ++i) {
        char path[32];
        std::snprintf(path, sizeof(path), "/dev/video%d", i);
        int fd = ::open(path, O_RDONLY | O_NONBLOCK);
        if (fd < 0) continue;
        struct v4l2_capability cap;
        std::memset(&cap, 0, sizeof(cap));
        if (::ioctl(fd, VIDIOC_QUERYCAP, &cap) == 0) {
            uint32_t caps = (cap.capabilities & V4L2_CAP_DEVICE_CAPS)
                                ? cap.device_caps
                                : cap.capabilities;
            if (caps & V4L2_CAP_VIDEO_CAPTURE) {
                out_indices[count++] = i;
            }
        }
        ::close(fd);
    }
    return count;
}

extern "C" void* vb_create_detector(const char* model_path, float score_thresh, float nms_thresh, int top_k) {
    if (!model_path) return nullptr;
    try {
        auto det = cv::FaceDetectorYN::create(
            std::string(model_path),
            "",
            cv::Size(320, 320),
            score_thresh,
            nms_thresh,
            top_k
        );
        if (det.empty()) return nullptr;
        return new DetectorHolder{det};
    } catch (const cv::Exception&) {
        return nullptr;
    }
}

extern "C" void vb_destroy_detector(void* ptr) {
    delete static_cast<DetectorHolder*>(ptr);
}

extern "C" void* vb_open_camera(int index, int width, int height) {
    auto* cap = new cv::VideoCapture();
    if (!cap->open(index, cv::CAP_V4L2)) {
        if (!cap->open(index)) {
            delete cap;
            return nullptr;
        }
    }
    cap->set(cv::CAP_PROP_FRAME_WIDTH, width);
    cap->set(cv::CAP_PROP_FRAME_HEIGHT, height);
    cap->set(cv::CAP_PROP_BUFFERSIZE, 1);
    return cap;
}

extern "C" void vb_close_camera(void* ptr) {
    auto* cap = static_cast<cv::VideoCapture*>(ptr);
    if (cap) {
        cap->release();
        delete cap;
    }
}

extern "C" int vb_read_and_detect(
    void* cam_ptr,
    void* det_ptr,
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
) {
    auto* cap = static_cast<cv::VideoCapture*>(cam_ptr);
    if (!cap || !cap->isOpened()) return -1;

    cv::Mat frame;
    if (!cap->read(frame) || frame.empty()) return -1;

    int fw = frame.cols;
    int fh = frame.rows;
    float scale = 1.0f;
    if (fw > max_w) scale = std::min(scale, static_cast<float>(max_w) / static_cast<float>(fw));
    if (fh > max_h) scale = std::min(scale, static_cast<float>(max_h) / static_cast<float>(fh));

    cv::Mat resized;
    if (scale < 0.999f) {
        int tw = std::max(16, static_cast<int>(fw * scale));
        int th = std::max(16, static_cast<int>(fh * scale));
        cv::resize(frame, resized, cv::Size(tw, th));
    } else {
        resized = frame;
    }

    int tw = resized.cols;
    int th = resized.rows;
    *out_w = tw;
    *out_h = th;

    if (out_rgb) {
        cv::Mat rgb;
        cv::cvtColor(resized, rgb, cv::COLOR_BGR2RGB);
        if (!rgb.isContinuous()) rgb = rgb.clone();
        std::memcpy(out_rgb, rgb.data, static_cast<size_t>(tw) * static_cast<size_t>(th) * 3);
    }

    if (out_gray_small && gray_w > 0 && gray_h > 0) {
        cv::Mat gray, gray_s;
        cv::cvtColor(resized, gray, cv::COLOR_BGR2GRAY);
        cv::resize(gray, gray_s, cv::Size(gray_w, gray_h));
        cv::GaussianBlur(gray_s, gray_s, cv::Size(9, 9), 0);
        if (!gray_s.isContinuous()) gray_s = gray_s.clone();
        std::memcpy(out_gray_small, gray_s.data, static_cast<size_t>(gray_w) * static_cast<size_t>(gray_h));
    }

    int found = 0;
    auto* holder = static_cast<DetectorHolder*>(det_ptr);
    if (holder && holder->det && out_faces && max_faces > 0) {
        try {
            holder->det->setInputSize(cv::Size(tw, th));
            cv::Mat faces;
            holder->det->detect(resized, faces);
            if (!faces.empty() && faces.cols >= 15 && faces.type() == CV_32F) {
                int n = std::min(faces.rows, max_faces);
                for (int i = 0; i < n; ++i) {
                    const float* r = faces.ptr<float>(i);
                    out_faces[i].x = r[0];
                    out_faces[i].y = r[1];
                    out_faces[i].w = r[2];
                    out_faces[i].h = r[3];
                    out_faces[i].re_x = r[4];
                    out_faces[i].re_y = r[5];
                    out_faces[i].le_x = r[6];
                    out_faces[i].le_y = r[7];
                    out_faces[i].nose_x = r[8];
                    out_faces[i].nose_y = r[9];
                    out_faces[i].rm_x = r[10];
                    out_faces[i].rm_y = r[11];
                    out_faces[i].lm_x = r[12];
                    out_faces[i].lm_y = r[13];
                    out_faces[i].score = r[14];
                }
                found = n;
            }
        } catch (const cv::Exception&) {
            found = 0;
        }
    }
    return found;
}