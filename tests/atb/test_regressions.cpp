// Bugs of upstream arthoolbox-c fixed by the Rust rewrite, checked through
// the C ABI.
#include <gtest/gtest.h>

#include <string_view>

#include "atb/string.h"
#include "atb/time.h"

namespace {

TEST(AtbRegressionTest, FromIntNegativeNonDecimalStaysInBuffer) {
  char buf[8] = {'.', '.', '.', '.', '.', '.', '.', '.'};
  atb_StrSpan dest = atb_StrSpan_From(buf + 2, 2);
  atb_StrSpan remaining = K_ATB_ANYSPAN_INVALID;
  atb_Error err = {};

  // Upstream wrote "FFFFFFFFFFFFFFFF" backwards from buf + 4.
  EXPECT_TRUE(atb_String_FromInt_i(-1, K_ATB_INT_HEX, dest, &remaining, &err));
  EXPECT_EQ(std::string_view(buf, sizeof(buf)), "..-1....");
  EXPECT_EQ(remaining.size, 0u);

  dest = atb_StrSpan_From(buf, 3);
  EXPECT_FALSE(atb_String_FromInt_i(-5, K_ATB_INT_BIN, dest, &remaining, &err));
  EXPECT_EQ(err.category, K_ATB_ERROR_GENERIC);
  EXPECT_EQ(err.code, K_ATB_ERROR_GENERIC_VALUE_TOO_LARGE);
}

TEST(AtbRegressionTest, FromIntMinValue) {
  char buf[32] = {};
  atb_StrSpan remaining = K_ATB_ANYSPAN_INVALID;
  EXPECT_TRUE(atb_String_FromInt_i(INTMAX_MIN, K_ATB_INT_DEC,
                                   atb_StrSpan_From(buf, sizeof(buf)),
                                   &remaining, nullptr));
  EXPECT_STREQ(buf, "-9223372036854775808");
}

TEST(AtbRegressionTest, TimespecSetReportsNanosecondOverflow) {
  timespec ts = {123, 456};
  // Upstream returned true and stored the unconverted stamp.
  EXPECT_FALSE(atb_timespec_Set(&ts, UINT64_MAX, K_ATB_MS));
  EXPECT_EQ(ts.tv_sec, 123);
  EXPECT_EQ(ts.tv_nsec, 456);
}

}  // namespace
