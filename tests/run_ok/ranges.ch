M: MODULE
  DCL small RANGE(0:5);
  DCL negative RANGE(-3:2);
  DCL wide RANGE(0:100);
  DCL n INT;

  small := 3;
  ASSERT small = 3;
  small +:= 1;
  ASSERT small = 4;
  negative := -3;
  ASSERT negative = -3;
  wide := small + 10;
  ASSERT wide = 14;
  n := small;
  ASSERT n = 4;
  wide := n;
  ASSERT wide = 4;
END M;
